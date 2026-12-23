// SPDX-License-Identifier: Apache-2.0
//! RTOS projects and installs.
//!
//! - FreeRTOS (MIT): the kernel is downloaded once (pinned SHA-256) into
//!   `<LOWLVL_HOME>/rtos/freertos/`; projects are a PC simulator (POSIX /
//!   Win32 port, built with CMake) or an Arduino sketch for a board.
//! - Zephyr (Apache-2.0): an isolated `west` workspace in
//!   `<LOWLVL_HOME>/rtos/zephyr/` with only the HALs and Zephyr SDK
//!   toolchains the chosen boards need.
//! - QNX OS 8.0 and the VxWorks SDK are proprietary: lowlvl-cli never
//!   downloads them. It finds the SDK the user installed, sets up the
//!   environment its scripts would, and scaffolds CMake projects.

use crate::cpp::cmake_presets;
use lowlvl_core::project_mode::RtosKind;
use lowlvl_core::rtos::catalog::Board;
use lowlvl_core::rtos::sdk::{Sdk, freertos_dir, rtos_dir, zephyr_workspace};
use std::path::{Path, PathBuf};

pub const FREERTOS_VERSION: &str = "V11.3.3";
pub const FREERTOS_ZIP: &str = "https://github.com/FreeRTOS/FreeRTOS-Kernel/releases/download/V11.3.3/FreeRTOS-KernelV11.3.3.zip";
pub const FREERTOS_SHA256: &str =
    "dd728be9ecfdcea4121b89ed015dff77eb0d3fa8ce2bff4b660da748b298990f";
pub const FREERTOS_SIZE: u64 = 5_101_072;
pub const ZEPHYR_VERSION: &str = "v4.5.1";
pub const ZEPHYR_SDK_VERSION: &str = "1.0.1";
pub const QNX_URL: &str = "https://www.qnx.com/getqnx";
pub const VXWORKS_URL: &str = "https://labs.windriver.com/vxworks-sdk/";

/// One install command. `program` is a bare tool name (found on PATH) or an
/// absolute path (a tool inside the new Python virtual environment).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub label: String,
    pub program: PathBuf,
    pub args: Vec<String>,
    pub cwd: Option<PathBuf>,
}

impl Step {
    pub fn display(&self) -> String {
        let mut s = self.program.display().to_string();
        for a in &self.args {
            s.push(' ');
            if a.contains(' ') {
                s.push('"');
                s.push_str(a);
                s.push('"');
            } else {
                s.push_str(a);
            }
        }
        s
    }
}

fn venv_bin(ws: &Path, tool: &str) -> PathBuf {
    if cfg!(windows) {
        ws.join(".venv").join("Scripts").join(format!("{tool}.exe"))
    } else {
        ws.join(".venv").join("bin").join(tool)
    }
}

/// Zephyr SDK toolchains a board needs (`west sdk install -t …`).
pub fn zephyr_toolchain(board: &Board) -> Option<&'static str> {
    let cpu = board.cpu.to_ascii_lowercase();
    match board.arch.as_str() {
        "host" => None,
        "xtensa" if cpu.contains("esp32-s3") => Some("xtensa-espressif_esp32s3_zephyr-elf"),
        "xtensa" if cpu.contains("esp32-s2") => Some("xtensa-espressif_esp32s2_zephyr-elf"),
        "xtensa" => Some("xtensa-espressif_esp32_zephyr-elf"),
        "riscv32" | "riscv64" => Some("riscv64-zephyr-elf"),
        "aarch64" => Some("aarch64-zephyr-elf"),
        "x86_64" => Some("x86_64-zephyr-elf"),
        "arm" => Some("arm-zephyr-eabi"),
        _ => None,
    }
}

/// HAL modules a board needs; everything else matching `hal_*` is skipped.
pub fn zephyr_hals(board: &Board) -> Vec<&'static str> {
    let id = board.id.as_str();
    let cpu = board.cpu.to_ascii_lowercase();
    let mut v = Vec::new();
    if cpu.contains("esp32") {
        v.push("hal_espressif");
    }
    if cpu.contains("renesas") {
        v.push("hal_renesas");
    }
    if cpu.contains("stm32") {
        v.push("hal_stm32");
    }
    if id.starts_with("nrf") {
        v.push("hal_nordic");
    }
    if cpu.contains("rp2040") || cpu.contains("rp2350") {
        v.push("hal_rpi_pico");
    }
    if id.starts_with("imx8") {
        v.push("hal_nxp");
    }
    if id.starts_with("rpi_4") || id.starts_with("rpi_5") {
        v.push("hal_broadcom");
    }
    if id.starts_with("mpfs") {
        v.push("hal_microchip");
    }
    v
}

/// Steps that set up the Zephyr workspace for `boards`.
pub fn zephyr_install_steps(lowlvl_home: &Path, python: &Path, boards: &[&Board]) -> Vec<Step> {
    let ws = zephyr_workspace(lowlvl_home);
    let west = venv_bin(&ws, "west");
    let py = venv_bin(&ws, "python");
    let mut hals: Vec<&str> = boards.iter().flat_map(|b| zephyr_hals(b)).collect();
    hals.sort_unstable();
    hals.dedup();
    let mut filter = vec!["-hal_.*".to_string()];
    filter.extend(hals.iter().map(|h| format!("+{h}")));
    let mut chains: Vec<&str> = boards.iter().filter_map(|b| zephyr_toolchain(b)).collect();
    chains.sort_unstable();
    chains.dedup();
    let step = |label: &str, program: &Path, args: &[&str], cwd: Option<&Path>| Step {
        label: label.into(),
        program: program.to_path_buf(),
        args: args.iter().map(|a| (*a).to_string()).collect(),
        cwd: cwd.map(Path::to_path_buf),
    };
    let ws_s = ws.display().to_string();
    let mut v = vec![
        step(
            "Create a Python virtual environment",
            python,
            &["-m", "venv", &format!("{ws_s}/.venv")],
            None,
        ),
        step(
            "Install west",
            &py,
            &["-m", "pip", "install", "--upgrade", "west"],
            None,
        ),
        step(
            "Fetch the Zephyr manifest",
            &west,
            &[
                "init",
                "-m",
                "https://github.com/zephyrproject-rtos/zephyr",
                "--mr",
                ZEPHYR_VERSION,
                &ws_s,
            ],
            None,
        ),
        step(
            "Keep only the HALs your boards need",
            &west,
            &["config", "manifest.project-filter", "--", &filter.join(",")],
            Some(&ws),
        ),
        step(
            "Download Zephyr and modules (shallow)",
            &west,
            &["update", "--narrow", "-o=--depth=1"],
            Some(&ws),
        ),
        step(
            "Install Zephyr's Python packages",
            &west,
            &["packages", "pip", "--install"],
            Some(&ws),
        ),
    ];
    if !chains.is_empty() {
        let sdk = ws
            .join(format!("zephyr-sdk-{ZEPHYR_SDK_VERSION}"))
            .display()
            .to_string();
        let mut args = vec![
            "sdk",
            "install",
            "--version",
            ZEPHYR_SDK_VERSION,
            "-d",
            &sdk,
            "-t",
        ];
        args.extend(chains.iter().copied());
        v.push(step(
            "Install only the needed Zephyr SDK toolchains",
            &west,
            &args,
            Some(&ws),
        ));
    }
    if hals.contains(&"hal_espressif") {
        v.push(step(
            "Fetch Espressif radio blobs",
            &west,
            &["blobs", "fetch", "hal_espressif"],
            Some(&ws),
        ));
    }
    v
}

/// The `west` of the lowlvl-cli workspace, if installed.
pub fn zephyr_west(lowlvl_home: &Path) -> Option<PathBuf> {
    Some(venv_bin(&zephyr_workspace(lowlvl_home), "west")).filter(|p| p.is_file())
}

/// Download and unpack the FreeRTOS kernel into `<LOWLVL_HOME>/rtos/freertos/`.
pub async fn install_freertos(
    lowlvl_home: &Path,
    progress: impl Fn(u64, u64) + Send,
) -> Result<PathBuf, String> {
    let tool = crate::cpp::PortableTool {
        id: "freertos",
        version: FREERTOS_VERSION,
        base: "https://github.com/FreeRTOS/FreeRTOS-Kernel/releases/download/V11.3.3/",
        file: "FreeRTOS-KernelV11.3.3.zip",
        sha256: FREERTOS_SHA256,
        size: FREERTOS_SIZE,
        provides: "FreeRTOS-Kernel",
    };
    let staging = rtos_dir(lowlvl_home).join("freertos").join(".download");
    let _ = std::fs::remove_dir_all(&staging);
    let unpacked = crate::cpp::install_portable_to(&tool, &staging, progress).await?;
    // The zip holds `FreeRTOS-KernelV11.3.3/…` (or the files at the top level).
    let inner = [
        unpacked.join(format!("FreeRTOS-Kernel{FREERTOS_VERSION}")),
        unpacked.join("FreeRTOS-Kernel"),
        unpacked.clone(),
    ]
    .into_iter()
    .find(|p| p.join("tasks.c").is_file())
    .ok_or("the FreeRTOS archive has an unexpected layout")?;
    let dest = freertos_dir(lowlvl_home);
    if dest.exists() {
        std::fs::remove_dir_all(&dest).map_err(|e| e.to_string())?;
    }
    std::fs::rename(&inner, &dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    let _ = std::fs::remove_dir_all(&staging);
    Ok(dest)
}

/// Environment a proprietary SDK's setup script would export, so builds run
/// without sourcing shell scripts.
pub fn sdk_env(sdk: &Sdk) -> Vec<(String, String)> {
    let mut env = Vec::new();
    let path_with = |dir: &Path| {
        let old = std::env::var_os("PATH").unwrap_or_default();
        let mut parts = vec![dir.to_path_buf()];
        parts.extend(std::env::split_paths(&old));
        std::env::join_paths(parts)
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    match sdk.os {
        RtosKind::Qnx => {
            if let Some(bin) = sdk.compiler.as_ref().and_then(|c| c.parent()) {
                if let Some(host) = bin.parent().and_then(Path::parent) {
                    env.push(("QNX_HOST".into(), host.display().to_string()));
                }
                env.push(("PATH".into(), path_with(bin)));
            }
            env.push((
                "QNX_TARGET".into(),
                sdk.root.join("target").join("qnx").display().to_string(),
            ));
        }
        RtosKind::Vxworks => {
            env.push(("WIND_SDK_HOME".into(), sdk.root.display().to_string()));
            env.push((
                "WIND_CC_SYSROOT".into(),
                sdk.root.join("vxsdk").join("sysroot").display().to_string(),
            ));
            if let Some(bin) = sdk.compiler.as_ref().and_then(|c| c.parent()) {
                env.push(("PATH".into(), path_with(bin)));
            }
        }
        RtosKind::Zephyr => {
            env.push(("ZEPHYR_BASE".into(), sdk.root.display().to_string()));
        }
        RtosKind::Freertos => {
            env.push((
                "FREERTOS_KERNEL_PATH".into(),
                sdk.root.display().to_string(),
            ));
        }
    }
    env
}

// ---- project templates ------------------------------------------------------

/// A new RTOS project: files relative to the project folder, and the file to open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scaffold {
    pub files: Vec<(String, String)>,
    pub open: String,
}

fn manifest(name: &str, os: RtosKind, transport: &str, env: &str) -> String {
    format!(
        "[project]\nname = \"{name}\"\nmode = \"rtos\"\nrtos = \"{}\"\ntransport = \"{transport}\"\ndefault_env = \"main\"\n\n[env.main]\n{env}",
        os.id()
    )
}

const FREERTOS_CONFIG: &str = r#"/* FreeRTOSConfig.h: edit in lowlvl-cli with RTOS Manager → Kernel Config. */
#ifndef FREERTOS_CONFIG_H
#define FREERTOS_CONFIG_H

#include <stdio.h>

#define configUSE_PREEMPTION 1
#define configUSE_IDLE_HOOK 0
#define configUSE_TICK_HOOK 0
#define configTICK_RATE_HZ 1000
#define configMAX_PRIORITIES 7
#define configMINIMAL_STACK_SIZE 1024
#define configMAX_TASK_NAME_LEN 16
#define configTICK_TYPE_WIDTH_IN_BITS TICK_TYPE_WIDTH_32_BITS
#define configIDLE_SHOULD_YIELD 1
#define configUSE_MUTEXES 1
#define configUSE_RECURSIVE_MUTEXES 1
#define configUSE_COUNTING_SEMAPHORES 1
#define configQUEUE_REGISTRY_SIZE 8
#define configSUPPORT_DYNAMIC_ALLOCATION 1
#define configSUPPORT_STATIC_ALLOCATION 0
#define configTOTAL_HEAP_SIZE ( ( size_t ) ( 256 * 1024 ) )
/* The simulator's stacks belong to host threads: overflow checks do not apply. */
#define configCHECK_FOR_STACK_OVERFLOW 0
#define configUSE_MALLOC_FAILED_HOOK 0
#define configUSE_TRACE_FACILITY 1
#define configUSE_STATS_FORMATTING_FUNCTIONS 1
#define configGENERATE_RUN_TIME_STATS 0
#define configUSE_TIMERS 1
#define configTIMER_TASK_PRIORITY ( configMAX_PRIORITIES - 1 )
#define configTIMER_QUEUE_LENGTH 10
#define configTIMER_TASK_STACK_DEPTH configMINIMAL_STACK_SIZE

#define INCLUDE_vTaskDelay 1
#define INCLUDE_vTaskDelete 1
#define INCLUDE_vTaskSuspend 1
#define INCLUDE_xTaskGetSchedulerState 1
#define INCLUDE_uxTaskGetStackHighWaterMark 1
#define INCLUDE_xTaskGetCurrentTaskHandle 1

#define configASSERT( x ) if( ( x ) == 0 ) { printf( "assert failed: %s:%d\n", __FILE__, __LINE__ ); for( ;; ); }

#endif /* FREERTOS_CONFIG_H */
"#;

const FREERTOS_SIM_MAIN: &str = r#"/* FreeRTOS on the PC simulator: a sensor task feeds a queue, a logger
 * task drains it, and a monitor task reports every task's state and
 * stack use for lowlvl-cli's Task Inspector (lines starting "lowlvl:"). */
#include <stdio.h>
#include <stdlib.h>
#include "FreeRTOS.h"
#include "queue.h"
#include "task.h"

#define STACK_WORDS 2048
static QueueHandle_t samples;

static unsigned long now_us( void )
{
    return ( unsigned long ) xTaskGetTickCount() * ( 1000000UL / configTICK_RATE_HZ );
}

static void trace( const char * event )
{
    printf( "lowlvl:trace %lu %s %s\n", now_us(), event, pcTaskGetName( NULL ) );
}

static void sensor_task( void * arg )
{
    ( void ) arg;
    int value = 0;
    for( ;; )
    {
        trace( "in" );
        value = ( value + 7 ) % 100;
        xQueueSend( samples, &value, portMAX_DELAY );
        trace( "block" );
        vTaskDelay( pdMS_TO_TICKS( 200 ) );
    }
}

static void logger_task( void * arg )
{
    ( void ) arg;
    int value;
    for( ;; )
    {
        trace( "block" );
        if( xQueueReceive( samples, &value, portMAX_DELAY ) == pdPASS )
        {
            trace( "in" );
            printf( "sample=%d\n", value );
        }
    }
}

static void monitor_task( void * arg )
{
    ( void ) arg;
    for( ;; )
    {
        vTaskDelay( pdMS_TO_TICKS( 1000 ) );
        UBaseType_t n = uxTaskGetNumberOfTasks();
        TaskStatus_t * list = pvPortMalloc( n * sizeof( TaskStatus_t ) );
        if( list == NULL )
        {
            continue;
        }
        n = uxTaskGetSystemState( list, n, NULL );
        for( UBaseType_t i = 0; i < n; i++ )
        {
            static const char * states[] = { "running", "ready", "blocked", "suspended", "deleted", "invalid" };
            unsigned free_words = ( unsigned ) list[ i ].usStackHighWaterMark;
            printf( "lowlvl:task name=%s state=%s prio=%u stack=%u free=%u\n",
                    list[ i ].pcTaskName,
                    states[ list[ i ].eCurrentState < 6 ? list[ i ].eCurrentState : 5 ],
                    ( unsigned ) list[ i ].uxCurrentPriority,
                    ( unsigned ) STACK_WORDS,
                    free_words );
        }
        vPortFree( list );
        fflush( stdout );
    }
}

int main( void )
{
#ifdef _WIN32
    /* Windows has no line buffering */
    setvbuf( stdout, NULL, _IONBF, 0 );
#else
    setvbuf( stdout, NULL, _IOLBF, 0 );
#endif
    samples = xQueueCreate( 8, sizeof( int ) );
    xTaskCreate( sensor_task, "sensor", STACK_WORDS, NULL, 2, NULL );
    xTaskCreate( logger_task, "logger", STACK_WORDS, NULL, 1, NULL );
    xTaskCreate( monitor_task, "monitor", STACK_WORDS, NULL, 3, NULL );
    printf( "FreeRTOS %s simulator running; Ctrl+C or [Stop] to end.\n", tskKERNEL_VERSION_NUMBER );
    vTaskStartScheduler();
    return 1;
}
"#;

fn freertos_sim_cmake(name: &str, win32: bool) -> String {
    let port = if win32 { "MSVC_MINGW" } else { "GCC_POSIX" };
    format!(
        r#"cmake_minimum_required(VERSION 3.21)
project({name} LANGUAGES C)

set(CMAKE_C_STANDARD 11)
set(CMAKE_EXPORT_COMPILE_COMMANDS ON)
set(FREERTOS_KERNEL_PATH "$ENV{{FREERTOS_KERNEL_PATH}}" CACHE PATH "FreeRTOS-Kernel folder")
set(FREERTOS_HEAP "4" CACHE STRING "FreeRTOS heap_N.c" FORCE)
set(FREERTOS_PORT {port} CACHE STRING "FreeRTOS port")

add_library(freertos_config INTERFACE)
target_include_directories(freertos_config SYSTEM INTERFACE include)
add_subdirectory(${{FREERTOS_KERNEL_PATH}} freertos_kernel)

add_executable({name} src/main.c)
target_link_libraries({name} PRIVATE freertos_kernel freertos_config)
"#
    )
}

/// Sketch for running FreeRTOS on an Arduino board.
fn freertos_sketch(board: &Board) -> (String, Vec<String>) {
    // The core decides: ESP32 cores have FreeRTOS built in (the UNO R4
    // WiFi's ESP32-S3 is only its USB/Wi-Fi co-processor).
    let esp = board
        .fqbn
        .as_deref()
        .is_some_and(|f| f.starts_with("esp32:"));
    let avr = board.arch == "avr";
    let fqbn = board.fqbn.as_deref().unwrap_or("");
    let stm32 = fqbn.starts_with("STMicroelectronics:");
    let rp2040 = fqbn.starts_with("rp2040:");
    // Each core ships (or needs) its own FreeRTOS port and header.
    let (include, stack, unit, start, lib) = if esp {
        // Built into the ESP32 core; setup() and loop() already run in a task.
        ("", 2048, "bytes", "", None)
    } else if avr {
        // Library "FreeRTOS" (feilipu); the scheduler starts after setup().
        (
            "#include <Arduino_FreeRTOS.h>\n",
            128,
            "words",
            "",
            Some("FreeRTOS"),
        )
    } else if stm32 {
        (
            "#include <STM32FreeRTOS.h>\n",
            256,
            "words",
            "  vTaskStartScheduler();\n",
            Some("STM32duino FreeRTOS"),
        )
    } else if rp2040 {
        // Including FreeRTOS.h switches the Pico core to FreeRTOS SMP.
        (
            "#include <FreeRTOS.h>\n#include <task.h>\n",
            256,
            "words",
            "",
            None,
        )
    } else {
        // Arduino Renesas core (UNO R4): Arduino_FreeRTOS is built in.
        (
            "#include <Arduino_FreeRTOS.h>\n",
            256,
            "words",
            "  vTaskStartScheduler();\n",
            None,
        )
    };
    let libs: Vec<String> = lib.into_iter().map(str::to_string).collect();
    let sketch = format!(
        r#"// FreeRTOS on {name}: two tasks, plus stack reports for lowlvl-cli's
// Task Inspector (Serial lines starting "lowlvl:"). Stack sizes are in {unit}.
{include}
#ifndef LED_BUILTIN
#define LED_BUILTIN 13
#endif

static const unsigned STACK = {stack};

static void report(const char *name, unsigned prio) {{
  Serial.print("lowlvl:task name=");
  Serial.print(name);
  Serial.print(" state=running prio=");
  Serial.print(prio);
  Serial.print(" stack=");
  Serial.print(STACK);
  Serial.print(" free=");
  Serial.println((unsigned)uxTaskGetStackHighWaterMark(NULL));
}}

static void blink(void *) {{
  pinMode(LED_BUILTIN, OUTPUT);
  for (;;) {{
    digitalWrite(LED_BUILTIN, !digitalRead(LED_BUILTIN));
    report("blink", 1);
    vTaskDelay(500 / portTICK_PERIOD_MS);
  }}
}}

static void count(void *) {{
  unsigned long n = 0;
  for (;;) {{
    Serial.print("count=");
    Serial.println(n++);
    report("count", 2);
    vTaskDelay(1000 / portTICK_PERIOD_MS);
  }}
}}

void setup() {{
  Serial.begin(115200);
  xTaskCreate(blink, "blink", STACK, NULL, 1, NULL);
  xTaskCreate(count, "count", STACK, NULL, 2, NULL);
{start}}}

void loop() {{
  // Everything runs in tasks.
}}
"#,
        name = board.name
    );
    (sketch, libs)
}

const ZEPHYR_MAIN: &str = r#"/* Zephyr: two threads at different priorities. The thread analyzer
 * prints stack use and CPU % every 5 s for lowlvl-cli's Task Inspector. */
#include <zephyr/kernel.h>
#include <zephyr/sys/printk.h>

#define STACK_SIZE 1024

static void producer(void *a, void *b, void *c)
{
	ARG_UNUSED(a);
	ARG_UNUSED(b);
	ARG_UNUSED(c);
	int n = 0;

	while (1) {
		printk("lowlvl:trace %llu in producer\n", k_ticks_to_us_floor64(k_uptime_ticks()));
		printk("sample=%d\n", n++);
		printk("lowlvl:trace %llu block producer\n", k_ticks_to_us_floor64(k_uptime_ticks()));
		k_msleep(250);
	}
}

static void heartbeat(void *a, void *b, void *c)
{
	ARG_UNUSED(a);
	ARG_UNUSED(b);
	ARG_UNUSED(c);

	while (1) {
		printk("lowlvl:trace %llu in heartbeat\n", k_ticks_to_us_floor64(k_uptime_ticks()));
		printk("alive at %lld ms\n", k_uptime_get());
		printk("lowlvl:trace %llu block heartbeat\n", k_ticks_to_us_floor64(k_uptime_ticks()));
		k_msleep(1000);
	}
}

K_THREAD_DEFINE(producer_id, STACK_SIZE, producer, NULL, NULL, NULL, 5, 0, 0);
K_THREAD_DEFINE(heartbeat_id, STACK_SIZE, heartbeat, NULL, NULL, NULL, 7, 0, 0);

int main(void)
{
	printk("Hello from Zephyr on %s\n", CONFIG_BOARD_TARGET);
	return 0;
}
"#;

const ZEPHYR_PRJ: &str = "# Kconfig for this app: edit in lowlvl-cli with RTOS Manager → Kernel Config.\nCONFIG_PRINTK=y\nCONFIG_THREAD_NAME=y\nCONFIG_THREAD_ANALYZER=y\nCONFIG_THREAD_ANALYZER_USE_PRINTK=y\nCONFIG_THREAD_ANALYZER_AUTO=y\nCONFIG_THREAD_ANALYZER_AUTO_INTERVAL=5\nCONFIG_THREAD_RUNTIME_STATS=y\n";

const POSIX_MAIN: &str = r#"/* A process with two POSIX threads: builds with qcc (QNX) or as an RTP
 * (VxWorks). Upload and run it over SSH from lowlvl-cli. */
#include <pthread.h>
#include <stdio.h>
#include <time.h>
#include <unistd.h>

static void *worker(void *arg)
{
    const char *name = arg;
    for (int i = 0; i < 5; i++) {
        printf("%s tick %d\n", name, i);
        fflush(stdout);
        usleep(200 * 1000);
    }
    return NULL;
}

int main(void)
{
    pthread_t a, b;
    pthread_create(&a, NULL, worker, "fast");
    pthread_create(&b, NULL, worker, "slow");
    pthread_join(a, NULL);
    pthread_join(b, NULL);
    puts("done");
    return 0;
}
"#;

const DKM_MAIN: &str = r#"/* VxWorks Downloadable Kernel Module: load it from the kernel shell with
 *   ld < hello.out
 * and run  helloStart  to spawn a task. */
#include <vxWorks.h>
#include <stdio.h>
#include <taskLib.h>

static void hello_task(void)
{
    for (int i = 0; i < 5; i++) {
        printf("hello from DKM task, tick %d\n", i);
        taskDelay(sysClkRateGet() / 4);
    }
}

STATUS helloStart(void)
{
    return taskSpawn("tHello", 100, 0, 8192, (FUNCPTR) hello_task, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0) == TASK_ID_ERROR ? ERROR : OK;
}
"#;

/// Files for a new RTOS project. `target` is the catalog target (Zephyr
/// board, `posix`/`win32`, a QNX/VxWorks BSP); `dkm` selects a VxWorks
/// kernel module instead of a real-time process.
pub fn scaffold(name: &str, os: RtosKind, board: &Board, dkm: bool) -> Result<Scaffold, String> {
    let support = board
        .support(os)
        .ok_or_else(|| format!("{} does not list {}", board.name, os.short()))?;
    let mut files: Vec<(String, String)> = Vec::new();
    let open = match os {
        RtosKind::Freertos if board.kind == lowlvl_core::rtos::catalog::Kind::Sim => {
            let win32 = support.target == "win32";
            files.push(("CMakeLists.txt".into(), freertos_sim_cmake(name, win32)));
            files.push(("CMakePresets.json".into(), cmake_presets(false)));
            files.push(("include/FreeRTOSConfig.h".into(), FREERTOS_CONFIG.into()));
            files.push(("src/main.c".into(), FREERTOS_SIM_MAIN.into()));
            files.push((
                ".clangd".into(),
                "CompileFlags:\n  CompilationDatabase: build/debug\n".into(),
            ));
            files.push((
                "lowlvl.toml".into(),
                manifest(name, os, "sim", &format!("kind = \"cmake\"\npreset = \"debug\"\ntarget = \"{name}\"\nboard = \"{}\"\n", support.target)),
            ));
            "src/main.c".to_string()
        }
        RtosKind::Freertos => {
            let fqbn = board.fqbn.clone().ok_or_else(|| {
                format!("{} runs FreeRTOS through its vendor SDK; create a C/C++ or Zephyr project instead", board.name)
            })?;
            let (sketch, libs) = freertos_sketch(board);
            files.push((format!("{name}.ino"), sketch));
            let libs = if libs.is_empty() {
                String::new()
            } else {
                format!(
                    "libraries = [{}]\n",
                    libs.iter()
                        .map(|l| format!("\"{l}\""))
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            };
            files.push((
                "lowlvl.toml".into(),
                manifest(
                    name,
                    os,
                    "usb",
                    &format!("fqbn = \"{fqbn}\"\n{libs}monitor_baud = 115200\n"),
                ),
            ));
            format!("{name}.ino")
        }
        RtosKind::Zephyr => {
            if !support.status.usable() || support.target.is_empty() {
                return Err(format!("{} does not run Zephyr", board.name));
            }
            files.push((
                "CMakeLists.txt".into(),
                format!("cmake_minimum_required(VERSION 3.20.0)\nfind_package(Zephyr REQUIRED HINTS $ENV{{ZEPHYR_BASE}})\nproject({name})\n\ntarget_sources(app PRIVATE src/main.c)\n"),
            ));
            files.push(("prj.conf".into(), ZEPHYR_PRJ.into()));
            files.push((
                "app.overlay".into(),
                "/* Devicetree overlay: add snippets from RTOS Manager → Kernel Config. */\n"
                    .into(),
            ));
            files.push(("src/main.c".into(), ZEPHYR_MAIN.into()));
            files.push((
                ".clangd".into(),
                "CompileFlags:\n  CompilationDatabase: build\n".into(),
            ));
            let transport = if board.kind == lowlvl_core::rtos::catalog::Kind::Sim {
                "sim"
            } else {
                "usb"
            };
            files.push((
                "lowlvl.toml".into(),
                manifest(
                    name,
                    os,
                    transport,
                    &format!("kind = \"west\"\nboard = \"{}\"\n", support.target),
                ),
            ));
            "src/main.c".to_string()
        }
        RtosKind::Qnx => {
            if !support.status.usable() {
                return Err(format!("{} does not run QNX", board.name));
            }
            let arch = if board.arch == "x86_64" {
                "gcc_ntox86_64"
            } else {
                "gcc_ntoaarch64le"
            };
            files.push((
                "cmake/qnx.cmake".into(),
                format!("# QNX SDP 8.0 cross toolchain (qcc from $QNX_HOST/usr/bin).\nset(CMAKE_SYSTEM_NAME QNX)\nset(CMAKE_SYSTEM_VERSION 8.0.0)\nset(CMAKE_C_COMPILER qcc)\nset(CMAKE_C_COMPILER_TARGET {arch})\nset(CMAKE_CXX_COMPILER q++)\nset(CMAKE_CXX_COMPILER_TARGET {arch})\nset(CMAKE_SYSROOT $ENV{{QNX_TARGET}})\n"),
            ));
            files.push((
                "CMakeLists.txt".into(),
                format!("cmake_minimum_required(VERSION 3.21)\nproject({name} LANGUAGES C)\nset(CMAKE_EXPORT_COMPILE_COMMANDS ON)\nadd_executable({name} src/main.c)\n"),
            ));
            files.push(("src/main.c".into(), POSIX_MAIN.into()));
            let transport = if board.kind == lowlvl_core::rtos::catalog::Kind::Sim {
                "sim"
            } else {
                "ssh"
            };
            files.push((
                "lowlvl.toml".into(),
                manifest(name, os, transport, &format!("kind = \"cmake\"\npreset = \"debug\"\ntarget = \"{name}\"\nboard = \"{}\"\ntoolchain_file = \"cmake/qnx.cmake\"\n", board.id)),
            ));
            "src/main.c".to_string()
        }
        RtosKind::Vxworks => {
            if !support.status.usable() {
                return Err(format!("{} has no free VxWorks SDK", board.name));
            }
            let (flag, out, src, body) = if dkm {
                ("-dkm", format!("{name}.out"), "src/dkm.c", DKM_MAIN)
            } else {
                ("-rtp", format!("{name}.vxe"), "src/main.c", POSIX_MAIN)
            };
            files.push((
                "cmake/vxworks.cmake".into(),
                format!("# VxWorks SDK: wr-cc / wr-c++ from $WIND_SDK_HOME (see the SDK README).\nset(CMAKE_SYSTEM_NAME Generic)\nset(CMAKE_C_COMPILER wr-cc)\nset(CMAKE_CXX_COMPILER wr-c++)\nset(CMAKE_C_FLAGS_INIT \"{flag}\")\nset(CMAKE_CXX_FLAGS_INIT \"{flag}\")\nset(CMAKE_EXE_LINKER_FLAGS_INIT \"{flag}\")\nset(CMAKE_TRY_COMPILE_TARGET_TYPE STATIC_LIBRARY)\n"),
            ));
            files.push((
                "CMakeLists.txt".into(),
                format!("cmake_minimum_required(VERSION 3.21)\nproject({name} LANGUAGES C)\nset(CMAKE_EXPORT_COMPILE_COMMANDS ON)\nadd_executable({out} {src})\n"),
            ));
            files.push((src.to_string(), body.into()));
            let transport = if board.kind == lowlvl_core::rtos::catalog::Kind::Sim {
                "sim"
            } else {
                "ssh"
            };
            files.push((
                "lowlvl.toml".into(),
                manifest(name, os, transport, &format!("kind = \"cmake\"\npreset = \"debug\"\ntarget = \"{out}\"\nboard = \"{}\"\ntoolchain_file = \"cmake/vxworks.cmake\"\n", board.id)),
            ));
            src.to_string()
        }
    };
    files.push((".gitignore".into(), "build/\n.lowlvl/\n".into()));
    Ok(Scaffold { files, open })
}

/// Write a scaffold into `parent/name` and return the file to open.
pub fn create_project(
    parent: &Path,
    name: &str,
    os: RtosKind,
    board: &Board,
    dkm: bool,
) -> Result<PathBuf, String> {
    if !crate::project::valid_sketch_name(name) {
        return Err(format!("'{name}' is not a valid project name"));
    }
    let s = scaffold(name, os, board, dkm)?;
    let dir = parent.join(name);
    if dir.exists() {
        return Err(format!("{} already exists", dir.display()));
    }
    for (rel, text) in &s.files {
        let p = dir.join(rel);
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        std::fs::write(&p, text).map_err(|e| format!("{}: {e}", p.display()))?;
    }
    Ok(dir.join(&s.open))
}

/// How to boot a QEMU / SSH target, shown in the Host-Target panel.
pub fn target_commands(os: RtosKind, board: &Board, exe: &str, ssh: Option<&str>) -> Vec<String> {
    let ssh = ssh.unwrap_or("root@<target-ip>");
    match os {
        RtosKind::Qnx if board.kind == lowlvl_core::rtos::catalog::Kind::Sim => {
            let arch = if board.arch == "x86_64" { "x86_64" } else { "aarch64le" };
            vec![
                format!("mkqnximage --type=qemu --arch={arch} --ssh-ident=none --build --run"),
                format!("scp -P 2222 build/debug/{exe} root@localhost:/tmp/"),
                format!("ssh -p 2222 root@localhost /tmp/{exe}"),
                "pdebug 8000 &   # on the target, then: ntoaarch64-gdb → target qnx <ip>:8000".into(),
            ]
        }
        RtosKind::Qnx => vec![
            format!("scp build/debug/{exe} {ssh}:/tmp/"),
            format!("ssh {ssh} /tmp/{exe}"),
            "pdebug 8000 &   # on the target, then attach with nto*-gdb: target qnx <ip>:8000".into(),
        ],
        RtosKind::Vxworks if board.kind == lowlvl_core::rtos::catalog::Kind::Sim => vec![
            "qemu-system-x86_64 -m 1G -kernel $WIND_SDK_HOME/vxsdk/bsps/<bsp>/vxWorks -nographic -net nic -net user,hostfwd=tcp::1534-:1534,hostfwd=tcp::2323-:23".into(),
            format!("# kernel shell: telnet localhost 2323 → rtpSp \"/host/build/debug/{exe}\""),
            "# debug: wrdbg / gdb from the SDK, connect to the target agent on port 1534".into(),
        ],
        RtosKind::Vxworks => vec![
            format!("scp build/debug/{exe} {ssh}:/ram0/"),
            format!("# kernel shell: rtpSp \"/ram0/{exe}\"   (DKM: ld < /ram0/{exe})"),
        ],
        RtosKind::Zephyr if board.id == "native_sim" => vec!["./build/zephyr/zephyr.exe".into()],
        RtosKind::Zephyr => vec![
            format!("west build -b {} -d build .", board.support(os).map_or("", |s| s.target.as_str())),
            "west flash -d build".into(),
            "west debug -d build   # GDB through the board's probe".into(),
        ],
        RtosKind::Freertos => vec![format!("./build/debug/{exe}")],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lowlvl_core::rtos::Catalog;

    fn b(id: &str) -> &'static Board {
        Catalog::bundled().get(id).unwrap()
    }

    #[test]
    fn scaffolds_for_every_os() {
        let d = tempfile::tempdir().unwrap();
        let cases = [
            ("sim", RtosKind::Freertos, "freertos_posix", "src/main.c"),
            ("win", RtosKind::Freertos, "freertos_win32", "src/main.c"),
            ("uno", RtosKind::Freertos, "uno_r3", "uno.ino"),
            ("r4", RtosKind::Freertos, "uno_r4_wifi", "r4.ino"),
            ("c6", RtosKind::Freertos, "xiao_esp32c6", "c6.ino"),
            ("f4", RtosKind::Freertos, "nucleo_f401re", "f4.ino"),
            ("pico", RtosKind::Freertos, "rpi_pico", "pico.ino"),
            ("zc6", RtosKind::Zephyr, "xiao_esp32c6", "src/main.c"),
            ("zsim", RtosKind::Zephyr, "native_sim", "src/main.c"),
            ("q", RtosKind::Qnx, "rpi_4b", "src/main.c"),
            ("qq", RtosKind::Qnx, "qemu_x86_64", "src/main.c"),
            ("v", RtosKind::Vxworks, "rpi_4b", "src/main.c"),
        ];
        for (name, os, board, open) in cases {
            let p = create_project(d.path(), name, os, b(board), false).unwrap();
            assert!(p.ends_with(open), "{name}: {}", p.display());
            let root = d.path().join(name);
            let m = lowlvl_core::manifest::Manifest::load(&root)
                .unwrap()
                .unwrap();
            assert_eq!(m.project.rtos, Some(os), "{name}");
            let info = lowlvl_core::project_mode::infer(&root);
            if matches!(os, RtosKind::Zephyr) {
                assert_eq!(info.rtos, Some(RtosKind::Zephyr));
            }
        }
        let uno = std::fs::read_to_string(d.path().join("uno/lowlvl.toml")).unwrap();
        assert!(uno.contains("libraries = [\"FreeRTOS\"]") && uno.contains("arduino:avr:uno"));
        let r4 = std::fs::read_to_string(d.path().join("r4/r4.ino")).unwrap();
        assert!(r4.contains("vTaskStartScheduler") && r4.contains("Arduino_FreeRTOS.h"));
        let c6 = std::fs::read_to_string(d.path().join("c6/c6.ino")).unwrap();
        assert!(
            !c6.contains("Arduino_FreeRTOS.h"),
            "ESP32 has FreeRTOS built in"
        );
        let f4 = std::fs::read_to_string(d.path().join("f4/f4.ino")).unwrap();
        assert!(
            f4.contains("STM32FreeRTOS.h")
                && f4.contains("vTaskStartScheduler")
                && !f4.contains("Arduino_FreeRTOS.h")
        );
        let f4m = std::fs::read_to_string(d.path().join("f4/lowlvl.toml")).unwrap();
        assert!(
            f4m.contains("libraries = [\"STM32duino FreeRTOS\"]"),
            "{f4m}"
        );
        let pico = std::fs::read_to_string(d.path().join("pico/pico.ino")).unwrap();
        assert!(pico.contains("#include <FreeRTOS.h>") && !pico.contains("vTaskStartScheduler"));
        let z = std::fs::read_to_string(d.path().join("zc6/lowlvl.toml")).unwrap();
        assert!(
            z.contains("board = \"xiao_esp32c6/esp32c6/hpcore\"")
                && z.contains("transport = \"usb\"")
        );
        let sim = std::fs::read_to_string(d.path().join("win/CMakeLists.txt")).unwrap();
        assert!(sim.contains("MSVC_MINGW"));
        let dkm =
            create_project(d.path(), "dkm", RtosKind::Vxworks, b("qemu_x86_64"), true).unwrap();
        assert!(dkm.ends_with("src/dkm.c"));
        assert!(
            std::fs::read_to_string(d.path().join("dkm/cmake/vxworks.cmake"))
                .unwrap()
                .contains("-dkm")
        );
        // MCUs cannot host QNX / VxWorks, and UNO R3 cannot run Zephyr.
        assert!(scaffold("x", RtosKind::Qnx, b("xiao_esp32c6"), false).is_err());
        assert!(scaffold("x", RtosKind::Zephyr, b("uno_r3"), false).is_err());
        assert!(scaffold("x", RtosKind::Vxworks, b("rpi_5"), false).is_err());
        assert!(
            create_project(
                d.path(),
                "sim",
                RtosKind::Freertos,
                b("freertos_posix"),
                false
            )
            .is_err()
        );
        assert!(
            create_project(
                d.path(),
                "../x",
                RtosKind::Freertos,
                b("freertos_posix"),
                false
            )
            .is_err()
        );
    }

    #[test]
    fn zephyr_install_is_targeted() {
        let d = tempfile::tempdir().unwrap();
        let steps = zephyr_install_steps(
            d.path(),
            Path::new("/usr/bin/python3"),
            &[b("xiao_esp32c6"), b("xiao_esp32s3"), b("uno_r4_wifi")],
        );
        let all: Vec<String> = steps.iter().map(Step::display).collect();
        let text = all.join("\n");
        assert!(text.contains("--mr v4.5.1"), "{text}");
        assert!(
            text.contains("-hal_.*,+hal_espressif,+hal_renesas"),
            "{text}"
        );
        assert!(
            text.contains("riscv64-zephyr-elf")
                && text.contains("xtensa-espressif_esp32s3_zephyr-elf")
                && text.contains("arm-zephyr-eabi")
        );
        assert!(!text.contains("aarch64-zephyr-elf"));
        assert!(text.contains("blobs fetch hal_espressif"));
        assert!(text.contains("--depth=1"));
        for s in &steps[1..] {
            assert!(s.program.is_absolute(), "{}", s.display());
        }
        let sim = zephyr_install_steps(d.path(), Path::new("/usr/bin/python3"), &[b("native_sim")]);
        assert!(
            !sim.iter().any(|s| s.args.contains(&"sdk".to_string())),
            "native_sim uses the host compiler"
        );
        assert!(zephyr_west(d.path()).is_none());
    }

    #[test]
    fn sdk_environment_and_target_commands() {
        let qnx = Sdk {
            os: RtosKind::Qnx,
            root: PathBuf::from("/h/qnx800"),
            version: Some("8.0".into()),
            env_script: None,
            compiler: Some(PathBuf::from("/h/qnx800/host/linux/x86_64/usr/bin/qcc")),
            notes: vec![],
        };
        let env = sdk_env(&qnx);
        let get = |k: &str| env.iter().find(|(a, _)| a == k).map(|(_, v)| v.clone());
        assert_eq!(
            get("QNX_HOST").as_deref(),
            Some("/h/qnx800/host/linux/x86_64")
        );
        let target = PathBuf::from("/h/qnx800").join("target").join("qnx");
        assert_eq!(get("QNX_TARGET").as_deref(), target.to_str());
        assert!(
            get("PATH")
                .unwrap()
                .starts_with("/h/qnx800/host/linux/x86_64/usr/bin")
        );
        let cmds = target_commands(RtosKind::Qnx, b("qemu_x86_64"), "app", None);
        assert!(cmds[0].starts_with("mkqnximage --type=qemu --arch=x86_64"));
        let z = target_commands(RtosKind::Zephyr, b("xiao_esp32s3"), "app", None);
        assert!(z[0].contains("xiao_esp32s3/esp32s3/procpu"));
        assert_eq!(zephyr_toolchain(b("native_sim")), None);
        assert_eq!(zephyr_toolchain(b("rpi_4b")), Some("aarch64-zephyr-elf"));
    }
}

/// End to end over the network (opt-in: `LOWLVL_NET_TEST=<empty dir>`):
/// install the pinned portable CMake + Ninja and the FreeRTOS kernel with
/// the IDE's own installers, then build and run the FreeRTOS PC simulator
/// template and read its task reports.
#[cfg(test)]
mod net_tests {
    use super::*;
    use crate::proc::{ProcEvent, ToolCommand};
    use lowlvl_core::rtos::Catalog;
    use lowlvl_core::rtos::trace::TaskTable;

    #[tokio::test]
    async fn freertos_simulator_builds_and_reports_tasks() {
        let Some(home) = std::env::var_os("LOWLVL_NET_TEST").map(PathBuf::from) else {
            return;
        };
        let tools = crate::cpp::portable_tools(std::env::consts::OS, std::env::consts::ARCH);
        for t in &tools {
            crate::cpp::install_portable(t, &home, |_, _| {})
                .await
                .unwrap();
        }
        let bins = crate::cpp::portable_bins(&home);
        let find = |n: &str| crate::toolchain::which_in(n, None, &bins);
        let cmake = find("cmake").expect("portable cmake");
        let ninja = find("ninja").expect("portable ninja");
        let kernel = install_freertos(&home, |_, _| {}).await.unwrap();
        assert!(kernel.join("tasks.c").is_file());
        let sdk = lowlvl_core::rtos::sdk::Probe {
            home: &home,
            lowlvl_home: &home,
            env: &|_| None,
        }
        .freertos()
        .unwrap();
        assert_eq!(sdk.version.as_deref(), Some(FREERTOS_VERSION));
        let board = Catalog::bundled()
            .get(if cfg!(windows) {
                "freertos_win32"
            } else {
                "freertos_posix"
            })
            .unwrap();
        let projects = home.join("projects");
        std::fs::create_dir_all(&projects).unwrap();
        let _ = std::fs::remove_dir_all(projects.join("sim"));
        create_project(&projects, "sim", RtosKind::Freertos, board, false).unwrap();
        let root = projects.join("sim");
        let path = std::env::join_paths(
            std::iter::once(ninja.parent().unwrap().to_path_buf()).chain(std::env::split_paths(
                &std::env::var_os("PATH").unwrap_or_default(),
            )),
        )
        .unwrap();
        let run = |args: Vec<String>| {
            ToolCommand::new(&cmake)
                .args(args)
                .cwd(&root)
                .env("PATH", &path)
                .env("FREERTOS_KERNEL_PATH", &kernel)
                .timeout(std::time::Duration::from_secs(300))
        };
        let mut configure = crate::cpp::cmake_configure_args(&root, "debug", true);
        configure.push("-G".into());
        configure.push("Ninja".into());
        let c = run(configure).run().await.unwrap();
        assert!(c.success(), "{}\n{}", c.stdout_lossy(), c.stderr_lossy());
        let b = run(crate::cpp::cmake_build_args("debug", Some("sim")))
            .run()
            .await
            .unwrap();
        assert!(b.success(), "{}\n{}", b.stdout_lossy(), b.stderr_lossy());
        assert!(root.join("build/debug/compile_commands.json").is_file());
        let exe = crate::cpp::cmake_executable(&root, "debug", "sim").unwrap();
        let (tx, mut rx) = tokio::sync::mpsc::channel(1024);
        let inter = ToolCommand::new(&exe).spawn_interactive(tx).unwrap();
        let mut table = TaskTable::default();
        let mut tl = lowlvl_core::rtos::trace::Timeline::default();
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(10);
        while let Ok(Some(ev)) = tokio::time::timeout_at(deadline, rx.recv()).await {
            if let ProcEvent::Stdout(l) = ev {
                table.feed(&l);
                tl.feed(&l);
            }
        }
        inter.task.abort();
        let names: Vec<String> = table.rows().iter().map(|r| r.name.clone()).collect();
        for n in ["sensor", "logger", "monitor", "IDLE"] {
            assert!(names.iter().any(|x| x == n), "{n} missing from {names:?}");
        }
        assert!(tl.lanes.iter().any(|l| l == "sensor") && !tl.spans.is_empty());
        // and a plain CMake C++ project with the same tools
        let _ = std::fs::remove_dir_all(projects.join("cpp"));
        crate::cpp::create_cmake_project(&projects, "cpp", "c++20", true).unwrap();
        let croot = projects.join("cpp");
        let cfg = ToolCommand::new(&cmake)
            .args(crate::cpp::cmake_configure_args(&croot, "debug", true))
            .cwd(&croot)
            .env("PATH", &path)
            .run()
            .await
            .unwrap();
        assert!(cfg.success(), "{}", cfg.stderr_lossy());
        let bld = ToolCommand::new(&cmake)
            .args(crate::cpp::cmake_build_args("debug", None))
            .cwd(&croot)
            .env("PATH", &path)
            .run()
            .await
            .unwrap();
        assert!(bld.success(), "{}", bld.stderr_lossy());
        let out = ToolCommand::new(crate::cpp::cmake_executable(&croot, "debug", "cpp").unwrap())
            .run_with_input(b"Grace\n".to_vec())
            .await
            .unwrap();
        assert!(out.stdout_lossy().contains("Hello, Grace!"));
    }
}
