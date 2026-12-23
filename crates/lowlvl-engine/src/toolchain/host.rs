// SPDX-License-Identifier: Apache-2.0
//! Host-native C/C++ builds (gcc / clang / zig cc) and `compile_commands.json`.

use super::Toolchains;
use crate::proc::{Output, ProcError, ProcEvent, ToolCommand};
use lowlvl_core::diag::{DiagnosticSet, Source, parse_gcc};
use serde::Serialize;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use tokio::sync::mpsc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum CompilerFamily {
    Clang,
    Gcc,
    Zig,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HostCompiler {
    pub family: CompilerFamily,
    /// C driver (`clang`, `gcc`, `zig`)
    pub cc: PathBuf,
    /// C++ driver (`clang++`, `g++`, `zig`)
    pub cxx: PathBuf,
}

impl HostCompiler {
    /// Pick a compiler. `preference` is `auto | clang | gcc | zig`.
    pub fn pick(tc: &Toolchains, preference: &str) -> Option<Self> {
        let clang = || {
            Some(Self {
                family: CompilerFamily::Clang,
                cc: tc.path("clang")?.to_path_buf(),
                cxx: tc.path("clang++")?.to_path_buf(),
            })
        };
        let gcc = || {
            Some(Self {
                family: CompilerFamily::Gcc,
                cc: tc.path("gcc")?.to_path_buf(),
                cxx: tc.path("g++")?.to_path_buf(),
            })
        };
        let zig = || {
            let z = tc.path("zig")?.to_path_buf();
            Some(Self {
                family: CompilerFamily::Zig,
                cc: z.clone(),
                cxx: z,
            })
        };
        match preference {
            "clang" => clang(),
            "gcc" => gcc(),
            "zig" => zig(),
            _ => clang().or_else(gcc).or_else(zig),
        }
    }
}

/// C++ if any source is C++ (or an Arduino sketch compiled natively).
pub fn is_cpp(sources: &[PathBuf]) -> bool {
    sources.iter().any(|s| {
        matches!(
            s.extension()
                .and_then(|e| e.to_str())
                .map(str::to_ascii_lowercase)
                .as_deref(),
            Some("cpp" | "cc" | "cxx" | "c++" | "ino")
        )
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostBuild {
    pub compiler: HostCompiler,
    pub sources: Vec<PathBuf>,
    pub output: PathBuf,
    /// `c17`, `c++17`, … (`None` → sensible default)
    pub std: Option<String>,
    pub flags: Vec<String>,
    pub include_dirs: Vec<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct HostBuildResult {
    pub output: Output,
    pub diagnostics: DiagnosticSet,
    /// Present when the build succeeded.
    pub exe: Option<PathBuf>,
}

impl HostBuild {
    fn driver(&self) -> &Path {
        if is_cpp(&self.sources) {
            &self.compiler.cxx
        } else {
            &self.compiler.cc
        }
    }

    fn std_flag(&self) -> String {
        let cpp = is_cpp(&self.sources);
        let std = self
            .std
            .clone()
            .unwrap_or_else(|| if cpp { "c++17".into() } else { "c17".into() });
        format!("-std={std}")
    }

    /// Flags shared by the build and `compile_commands.json` (no sources/output).
    pub fn common_flags(&self) -> Vec<OsString> {
        let mut a: Vec<OsString> = Vec::new();
        if self.compiler.family == CompilerFamily::Zig {
            a.push(if is_cpp(&self.sources) {
                "c++".into()
            } else {
                "cc".into()
            });
        }
        a.push(self.std_flag().into());
        a.push("-fdiagnostics-color=never".into());
        a.push("-Wall".into());
        // clang++ on Windows uses the MSVC STL, which refuses a clang older
        // than it expects although small programs build fine.
        if cfg!(windows) && self.compiler.family == CompilerFamily::Clang && is_cpp(&self.sources) {
            a.push("-D_ALLOW_COMPILER_AND_STL_VERSION_MISMATCH".into());
        }
        for inc in &self.include_dirs {
            let mut f = OsString::from("-I");
            f.push(inc);
            a.push(f);
        }
        a.extend(self.flags.iter().map(OsString::from));
        a
    }

    /// Full argument list for compiling and linking in one step.
    pub fn args(&self) -> Vec<OsString> {
        let mut a = self.common_flags();
        // A lone `.ino` compiled natively must be treated as C++.
        if self
            .sources
            .iter()
            .any(|s| s.extension().is_some_and(|e| e == "ino"))
        {
            a.push("-x".into());
            a.push("c++".into());
        }
        a.extend(self.sources.iter().map(|s| s.as_os_str().to_os_string()));
        a.push("-o".into());
        a.push(self.output.as_os_str().to_os_string());
        a
    }

    pub fn command(&self) -> ToolCommand {
        ToolCommand::new(self.driver()).args(self.args())
    }

    pub async fn compile(&self) -> Result<HostBuildResult, ProcError> {
        // Linkers do not create folders. If this fails, their message says so.
        if let Some(dir) = self.output.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let output = self.command().run().await?;
        let diagnostics = DiagnosticSet::new(parse_gcc(&output.stderr, Source::Compiler));
        let exe = (output.success() && self.output.is_file()).then(|| self.output.clone());
        Ok(HostBuildResult {
            output,
            diagnostics,
            exe,
        })
    }

    /// `compile_commands.json` entries for every source.
    pub fn compile_commands(&self, directory: &Path) -> serde_json::Value {
        let entries: Vec<serde_json::Value> = self
            .sources
            .iter()
            .map(|src| {
                let mut args: Vec<String> = vec![self.driver().to_string_lossy().into_owned()];
                args.extend(
                    self.common_flags()
                        .iter()
                        .map(|a| a.to_string_lossy().into_owned()),
                );
                args.push("-c".into());
                args.push(src.to_string_lossy().into_owned());
                serde_json::json!({
                    "directory": directory.to_string_lossy(),
                    "file": src.to_string_lossy(),
                    "arguments": args,
                })
            })
            .collect();
        serde_json::Value::Array(entries)
    }

    /// Write `compile_commands.json` into `directory` atomically.
    pub fn write_compile_commands(&self, directory: &Path) -> std::io::Result<PathBuf> {
        let path = directory.join("compile_commands.json");
        let tmp = directory.join(".compile_commands.json.tmp");
        let text = serde_json::to_string_pretty(&self.compile_commands(directory))
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, &path)?;
        Ok(path)
    }
}

/// Run a built program non-interactively (stdin closed), streaming its output.
/// The TUI uses `ToolCommand::spawn_interactive` instead so users can type input.
pub async fn run_program(
    exe: &Path,
    args: &[String],
    cwd: &Path,
    tx: mpsc::Sender<ProcEvent>,
) -> Result<Option<i32>, ProcError> {
    ToolCommand::new(exe).args(args).cwd(cwd).stream(tx).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::toolchain::DetectedTool;

    fn tc(ids: &[&str]) -> Toolchains {
        let mut t = Toolchains::default();
        for id in ids {
            t.tools.insert(
                (*id).to_string(),
                DetectedTool {
                    id: (*id).to_string(),
                    path: PathBuf::from(format!("/usr/bin/{id}")),
                    version: None,
                },
            );
        }
        t
    }

    #[test]
    fn picks_compilers() {
        assert_eq!(
            HostCompiler::pick(&tc(&["gcc", "g++", "clang", "clang++"]), "auto")
                .unwrap()
                .family,
            CompilerFamily::Clang
        );
        assert_eq!(
            HostCompiler::pick(&tc(&["gcc", "g++", "clang", "clang++"]), "gcc")
                .unwrap()
                .family,
            CompilerFamily::Gcc
        );
        assert_eq!(
            HostCompiler::pick(&tc(&["gcc", "g++"]), "auto")
                .unwrap()
                .family,
            CompilerFamily::Gcc
        );
        assert_eq!(
            HostCompiler::pick(&tc(&["zig"]), "auto").unwrap().family,
            CompilerFamily::Zig
        );
        assert!(HostCompiler::pick(&tc(&["clang"]), "clang").is_none());
        assert!(HostCompiler::pick(&tc(&[]), "auto").is_none());
    }

    #[test]
    fn args_for_cpp_and_c() {
        let b = HostBuild {
            compiler: HostCompiler::pick(&tc(&["clang", "clang++"]), "auto").unwrap(),
            sources: vec!["/p/main.cpp".into()],
            output: "/p/build/main".into(),
            std: None,
            flags: vec!["-O2".into()],
            include_dirs: vec!["/p/include".into()],
        };
        let args: Vec<String> = b
            .args()
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .filter(|a| !(cfg!(windows) && a.contains("STL_VERSION_MISMATCH")))
            .collect();
        assert_eq!(
            args,
            [
                "-std=c++17",
                "-fdiagnostics-color=never",
                "-Wall",
                "-I/p/include",
                "-O2",
                "/p/main.cpp",
                "-o",
                "/p/build/main"
            ]
        );
        assert_eq!(b.command().program(), Path::new("/usr/bin/clang++"));

        let c = HostBuild {
            sources: vec!["/p/a.c".into()],
            std: Some("c11".into()),
            ..b.clone()
        };
        assert_eq!(c.command().program(), Path::new("/usr/bin/clang"));
        assert!(c.args().iter().any(|a| a == "-std=c11"));

        let z = HostBuild {
            compiler: HostCompiler::pick(&tc(&["zig"]), "zig").unwrap(),
            ..b.clone()
        };
        assert_eq!(z.args()[0], "c++");

        let ino = HostBuild {
            sources: vec!["/p/s.ino".into()],
            ..b
        };
        assert!(ino.args().windows(2).any(|w| w[0] == "-x" && w[1] == "c++"));
    }

    #[test]
    fn compile_commands_json() {
        let b = HostBuild {
            compiler: HostCompiler::pick(&tc(&["gcc", "g++"]), "gcc").unwrap(),
            sources: vec!["/p/a.c".into(), "/p/b.c".into()],
            output: "/p/out".into(),
            std: None,
            flags: vec![],
            include_dirs: vec![],
        };
        let v = b.compile_commands(Path::new("/p"));
        let arr = v.as_array().unwrap();
        assert_eq!(arr.len(), 2);
        assert_eq!(arr[1]["file"], "/p/b.c");
        let args = arr[0]["arguments"].as_array().unwrap();
        assert_eq!(args[0], "/usr/bin/gcc");
        assert_eq!(args[args.len() - 2], "-c");
        let dir = tempfile::tempdir().unwrap();
        let p = b.write_compile_commands(dir.path()).unwrap();
        let back: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
        assert_eq!(back.as_array().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn compile_creates_the_output_folder() {
        let dir = tempfile::tempdir().unwrap();
        let output = dir.path().join("cache/cpp-runs/average");
        let b = HostBuild {
            compiler: HostCompiler {
                family: CompilerFamily::Gcc,
                cc: "/no/such/compiler".into(),
                cxx: "/no/such/compiler".into(),
            },
            sources: vec![dir.path().join("average.cpp")],
            output: output.clone(),
            std: None,
            flags: vec![],
            include_dirs: vec![],
        };
        assert!(b.compile().await.is_err());
        assert!(output.parent().unwrap().is_dir());
    }

    /// Build and run one file the way the IDE does, with the compiler of this
    /// computer (skipped when there is none).
    #[tokio::test]
    async fn a_single_file_builds_and_runs_on_a_fresh_install() {
        let tools = crate::toolchain::detect(&Default::default()).await;
        let Some(compiler) = HostCompiler::pick(&tools, "auto") else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("average.cpp");
        std::fs::write(
            &source,
            "#include <cstdio>\nint main() { std::printf(\"average %d\\n\", 15 / 3); }\n",
        )
        .unwrap();
        let output = crate::cpp::single_file_output(&dir.path().join("home"), &source);
        let b = HostBuild {
            compiler,
            sources: vec![source],
            output,
            std: Some("c++17".into()),
            flags: crate::cpp::single_file_flags("-O0"),
            include_dirs: vec![],
        };
        let r = b.compile().await.unwrap();
        let exe = r
            .exe
            .unwrap_or_else(|| panic!("{}", r.output.stderr_lossy()));
        let out = ToolCommand::new(exe).run().await.unwrap();
        assert_eq!(out.stdout_lossy().trim(), "average 5");
    }
}
