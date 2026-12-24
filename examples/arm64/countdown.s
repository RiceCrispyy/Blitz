.text
mov w0, #3
mov w1, #1
loop:
sub w0, w0, w1
cbnz w0, loop
mov x0, #42
movk x0, #1, lsl #32
ret
