# void apply(int32_t *values, uint32_t count, int32_t (*f)(int32_t))
#   a0 = values, a1 = count, a2 = address of f

    .text
    .globl apply
apply:
    # TODO: save ra and the s registers you use

    # TODO: call f for each value

    # TODO: restore them
    ret
