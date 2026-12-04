#!/usr/bin/env python3
"""Test-only ptrace syscall accounting for a Linux x86-64 Blitz ELF.

Observe mmap/munmap syscall exit values and concrete addresses. Does not
instrument, modify, or change the compiler's normal native code generation.
Requires Linux ptrace access and x86-64 Linux user_regs_struct layout.
"""
import ctypes
import os
import signal
import sys

class Regs(ctypes.Structure):
    _fields_ = [(n, ctypes.c_ulonglong) for n in (
        'r15 r14 r13 r12 rbp rbx r11 r10 r9 r8 rax rcx rdx rsi rdi '
        'orig_rax rip cs eflags rsp ss fs_base gs_base ds es fs gs').split()]

libc = ctypes.CDLL(None, use_errno=True)
libc.ptrace.restype = ctypes.c_long
libc.ptrace.argtypes = [ctypes.c_uint, ctypes.c_uint, ctypes.c_void_p, ctypes.c_void_p]
PTRACE_TRACEME, PTRACE_GETREGS, PTRACE_SYSCALL = 0, 12, 24
PTRACE_SETOPTIONS, PTRACE_O_TRACESYSGOOD = 0x4200, 1

def ptrace(op, pid, arg=0, data=0):
    result = libc.ptrace(op, pid, arg, data)
    if result == -1:
        err = ctypes.get_errno()
        raise OSError(err, os.strerror(err))
    return result

def trace(binary):
    pid = os.fork()
    if pid == 0:
        try:
            ptrace(PTRACE_TRACEME, 0)
            os.execv(binary, [binary])
        except BaseException as e:
            print(f'child setup error: {e}', file=sys.stderr)
            os._exit(127)
    status = os.waitpid(pid, 0)[1]
    assert os.WIFSTOPPED(status), f'exec trap not received: {status}'
    ptrace(PTRACE_SETOPTIONS, pid, 0, PTRACE_O_TRACESYSGOOD)
    entering = True
    pending = None
    live = {}
    count_alloc = count_free = 0
    while True:
        ptrace(PTRACE_SYSCALL, pid)
        _, status = os.waitpid(pid, 0)
        if os.WIFEXITED(status):
            assert os.WEXITSTATUS(status) == 42, f'program exit {os.WEXITSTATUS(status)}'
            break
        if os.WIFSIGNALED(status):
            raise AssertionError(f'program signaled {os.WTERMSIG(status)}')
        sig = os.WSTOPSIG(status)
        if sig != signal.SIGTRAP | 0x80:
            raise AssertionError(f'unexpected syscall trace signal {sig}')
        regs = Regs()
        ptrace(PTRACE_GETREGS, pid, 0, ctypes.addressof(regs))
        if entering:
            pending = (regs.orig_rax, regs.rdi)
        elif pending[0] == 9:  # mmap exit, rax = concrete address
            addr = regs.rax
            assert addr < (1 << 63), f'mmap failed with rax {addr:#x}'
            assert addr not in live, f'address still live at allocation: {addr:#x}'
            count_alloc += 1
            live[addr] = count_alloc
            print(f'alloc #{count_alloc}: {addr:#x}')
        elif pending[0] == 11:  # munmap exit, rdi = concrete address
            addr = pending[1]
            assert regs.rax == 0, f'munmap failed: {regs.rax:#x}'
            assert addr in live, f'double/invalid free: {addr:#x}'
            count_free += 1
            print(f'free  #{count_free}: {addr:#x}, allocation #{live.pop(addr)}')
        entering = not entering
    assert not live, f'leaked allocations: {live}'
    assert count_alloc == count_free, (count_alloc, count_free)
    print(f'PASS allocations={count_alloc} frees={count_free} remaining=0 exit=42')

if __name__ == '__main__':
    trace(os.path.abspath(sys.argv[1]))
