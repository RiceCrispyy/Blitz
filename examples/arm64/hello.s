.global _start
.text
_start:
    mov x0, #1
    adr x1, message
    mov x2, #message_end-message
    mov x8, #64
    svc #0
    mov x0, #0
    mov x8, #93
    svc #0
message:
    .ascii "Hello from ARM64!\n"
message_end:
    .balign 4
