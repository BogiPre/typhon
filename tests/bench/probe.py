"""What this computer can count, for a decision about the pipeline."""

import ctypes, os, platform, shutil, statistics, struct, subprocess, sys, time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from bench.measure import IS_MAC, RUST, SMALLEST, Case, counters


def show(*command):
    done = subprocess.run(command, capture_output=True, text=True)
    print("$", *command, "->", done.returncode)
    print((done.stdout + done.stderr).strip()[:1500], flush=True)


def spread(values):
    low, middle, high = min(values), statistics.median(values), max(values)
    return f"median {middle:>16,.0f}  spread {(high - low) / middle if middle else 0:9.4%}"


def perf_event(kind, config, process, extra=0):
    # perf_event_attr: type, size, config, period, sample_type, read_format, flags
    # flags: disabled 1, inherit 2, exclude_kernel 1<<5, exclude_hv 1<<6, enable_on_exec 1<<12
    attr = struct.pack("IIQQQQQ", kind, 112, config, 0, 0, 0, 1 | 2 | 1 << 5 | 1 << 6 | 1 << 12).ljust(112, b"\0")
    number = {"x86_64": 298, "aarch64": 241}[platform.machine()]
    libc = ctypes.CDLL(None, use_errno=True)
    fd = libc.syscall(number, attr, process, -1, -1, 0)
    return fd if fd >= 0 else -ctypes.get_errno()


def run(command):
    """time, cpu, counters"""
    begin = time.perf_counter()
    if IS_MAC:
        process = subprocess.Popen(command, stdout=subprocess.DEVNULL)
        os.waitid(os.P_PID, process.pid, os.WEXITED | os.WNOWAIT)
        found = counters(process.pid)
    else:
        gate, go = os.pipe()
        child = os.fork()
        if not child:
            os.close(go); os.read(gate, 1)
            os.dup2(os.open("/dev/null", os.O_WRONLY), 1)
            os.execvp(command[0], command)
        os.close(gate)
        fds = {name: perf_event(0, config, child) for name, config in (("cycles", 0), ("ran", 1))}
        os.write(go, b"x"); os.close(go)
        os.waitid(os.P_PID, child, os.WEXITED | os.WNOWAIT)
        found = {}
        for name, fd in fds.items():
            found[name] = float(struct.unpack("Q", os.read(fd, 8))[0]) if fd >= 0 else float(fd)
            if fd >= 0: os.close(fd)
        process = None
        pid = child
    _, status, usage = os.wait4(process.pid if process else pid, 0)
    if process: process.returncode = 0
    found["time"] = (time.perf_counter() - begin) * 1e6
    found["work"] = (usage.ru_utime + usage.ru_stime) * 1e6
    found["rss"] = usage.ru_maxrss * (1 if IS_MAC else 1024)
    return found


print(platform.platform(), os.cpu_count(), "cores", os.getloadavg())
if IS_MAC:
    show("sysctl", "-n", "machdep.cpu.brand_string", "hw.memsize", "kern.hv_vmm_present")
else:
    show("lscpu")
    show("sh", "-c", "ls /sys/bus/event_source/devices; cat /proc/sys/kernel/perf_event_paranoid")
    print("perf:", shutil.which("perf"), "valgrind:", shutil.which("valgrind"), "qemu:", shutil.which("qemu-x86_64"))
    show("sudo", "sysctl", "kernel.perf_event_paranoid=-1")
    show("perf", "stat", "-e", "instructions:u,cycles:u", "true") if shutil.which("perf") else None
    show("apt-cache", "policy", "valgrind")
for name, folder in (("hello", "small"), ("fib", "small"), ("sort", "small"), ("lookups", "small"), ("orders", "large")):
    built = f"{os.environ['RUNNER_TEMP']}/{name}"
    subprocess.run([*RUST, *SMALLEST, str(Case(name, folder).rust), "-o", built], check=True)
    runs = [run([built]) for _ in range(15)]
    print(name)
    for measure in runs[0]:
        print(f"  {measure:8}{spread([r[measure] for r in runs])}", flush=True)
if not IS_MAC:
    begin = time.perf_counter()
    done = subprocess.run("sudo apt-get install -y --no-install-recommends valgrind", shell=True, capture_output=True, text=True)
    print("install valgrind:", done.returncode, f"{time.perf_counter() - begin:.1f} s", done.stderr[-300:])
    show("valgrind", "--version")
    for name in ("hello", "fib", "sort", "lookups", "orders"):
        built = f"{os.environ['RUNNER_TEMP']}/{name}"
        for tool in (["--tool=none"], ["--tool=cachegrind", "--cache-sim=no", "--cachegrind-out-file=/dev/null"]):
            found = []
            begin = time.perf_counter()
            for _ in range(3):
                done = subprocess.run(["valgrind", *tool, built], stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
                found += [line.split()[-1] for line in done.stderr.splitlines() if "I refs" in line or "I  refs" in line]
            print(name, tool[0], done.returncode, f"{(time.perf_counter() - begin) / 3:.2f} s per run", found, done.stderr[-200:] if done.returncode else "", flush=True)
