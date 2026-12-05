#!/usr/bin/env python3
"""Quick probe of a game running in DBox: CPU, RAM, GPU, signs of a hang, DXMT configuration.

Usage:   python3 scripts/game-probe.py <exe> [--secs N] [--no-sample]
Example: python3 scripts/game-probe.py fczf.exe

Run it while the game is running (or frozen: run it RIGHT AWAY, before closing anything). Results print to the screen;
the `sample` file (stacks of all threads) is saved at ~/Library/Logs/DBox/apps/<exe>-probe-<time>.sample.txt.
Read-only: it does not kill or change anything.
"""
import argparse
import ctypes
import os
import re
import subprocess
import sys
import time

LOG_DIR = os.path.expanduser("~/Library/Logs/DBox/apps")


def sh(*args, timeout=60):
    try:
        return subprocess.run(args, capture_output=True, text=True, timeout=timeout).stdout
    except (subprocess.TimeoutExpired, FileNotFoundError):
        return ""


def wine_procs():
    """{pid: [program files opened (txt)]} for every Wine process."""
    out = sh("lsof", "-c", "wine", "-a", "-d", "txt", "-Fpn")
    procs, pid = {}, None
    for line in out.splitlines():
        if line.startswith("p"):
            pid = int(line[1:])
            procs.setdefault(pid, [])
        elif line.startswith("n") and pid:
            procs[pid].append(line[1:])
    return procs


def cwd_of(pid):
    out = sh("lsof", "-a", "-p", str(pid), "-d", "cwd", "-Fn")
    return next((l[1:] for l in out.splitlines() if l.startswith("n")), "")


def ps_info(pid):
    out = sh("ps", "-o", "%cpu=,rss=,lstart=,command=", "-p", str(pid)).strip()
    if not out:
        return None
    p = out.split(None, 7)
    return {"cpu": float(p[0]), "rss_mb": int(p[1]) // 1024, "start": " ".join(p[2:7]),
            "cmd": p[7][:90] if len(p) > 7 else ""}


def threads(pid):
    out = sh("ps", "-M", "-p", str(pid))
    return max(0, len(out.splitlines()) - 1)


def uptime_ns():
    lib = ctypes.CDLL("/usr/lib/libSystem.B.dylib")
    lib.clock_gettime_nsec_np.restype = ctypes.c_uint64
    return lib.clock_gettime_nsec_np(8)  # CLOCK_UPTIME_RAW, same epoch as lastSubmittedTime


def gpu_snapshot():
    """(system-wide GPU usage %, {pid: (total GPU time ns, last command submission ns)})."""
    dev = sh("ioreg", "-r", "-c", "IOAccelerator", "-d", "1")
    m = re.search(r'"Device Utilization %"=(\d+)', dev)
    util = int(m.group(1)) if m else -1
    clients = {}
    o = sh("ioreg", "-l", "-w0", "-r", "-c", "AGXDeviceUserClient")
    for blk in o.split("+-o AGXDeviceUserClient")[1:]:
        c = re.search(r'IOUserClientCreator" = "pid (\d+),', blk)
        if not c:
            continue
        pid = int(c.group(1))
        acc = sum(int(x) for x in re.findall(r'accumulatedGPUTime"=(\d+)', blk))
        last = max([int(x) for x in re.findall(r'lastSubmittedTime"=(\d+)', blk)] or [0])
        a0, l0 = clients.get(pid, (0, 0))
        clients[pid] = (a0 + acc, max(l0, last))
    return util, clients


def stuck_threads(sample_txt):
    """Threads that spend the whole sampling time in a GPU wait function (sign of a stuck GPU)."""
    hits = []
    blocks = re.split(r"\n    (?=\d+ Thread_)", sample_txt)
    for b in blocks:
        head = re.match(r"(\d+) (Thread_\d+(?::? [^\n]+)?)", b)
        if not head:
            continue
        total = int(head.group(1))
        for fn in ("waitUntilCompleted", "waitUntilScheduled", "nextDrawable"):
            m = re.search(r"(\d+) [^\n]*" + fn, b)
            if m and int(m.group(1)) >= total * 0.95:
                hits.append(f"{head.group(2).strip()} -> {fn}")
    return hits


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("exe", help="tên file exe của game, vd fczf.exe")
    ap.add_argument("--secs", type=int, default=3, help="thời gian đo GPU và lấy mẫu (giây)")
    ap.add_argument("--no-sample", action="store_true", help="bỏ bước sample (nhanh hơn)")
    a = ap.parse_args()
    exe = a.exe.lower()

    procs = wine_procs()
    games = [p for p, files in procs.items() if any(f.lower().endswith("/" + exe) for f in files)]
    server = [p for p, files in procs.items() if any(f.endswith("/wineserver") for f in files)]
    server = server or [int(x) for x in sh("pgrep", "-x", "wineserver").split()]
    print(f"== game-probe {a.exe}  {time.strftime('%Y-%m-%d %H:%M:%S')}")
    print(f"wineserver: {'đang chạy (pid ' + ','.join(map(str, server)) + ')' if server else 'KHÔNG chạy'}")

    if not games:
        print(f"Không thấy tiến trình nào chạy {a.exe}.")
    game_dir = ""
    for pid in games:
        info = ps_info(pid)
        if not info:
            continue
        game_dir = game_dir or cwd_of(pid)
        print(f"\n-- pid {pid}: CPU {info['cpu']:.0f}%  RAM {info['rss_mb']} MB  luồng {threads(pid)}"
              f"  khởi động {info['start']}")
    if len(games) > 1:
        print(f"CẢNH BÁO: {len(games)} bản {a.exe} cùng chạy (có bản mồ côi từ phiên trước?).")

    # GPU: measure twice, --secs seconds apart.
    u1, g1 = gpu_snapshot()
    time.sleep(a.secs)
    u2, g2 = gpu_snapshot()
    now = uptime_ns()
    print(f"\nGPU toàn máy: {u1}% -> {u2}%")
    top = sorted(((g2[p][0] - g1.get(p, (0, 0))[0]) / (a.secs * 1e9) * 100, p) for p in g2)[::-1][:3]
    print("Dùng GPU nhiều nhất: " + (", ".join(f"pid {p} {v:.0f}%" for v, p in top if v >= 1) or "-"))
    verdict = []
    for pid in games:
        acc, last = g2.get(pid, (0, 0))
        if not last:
            print(f"pid {pid}: chưa dùng Metal.")
            continue
        busy = (acc - g1.get(pid, (0, 0))[0]) / (a.secs * 1e9) * 100
        age = (now - last) / 1e9
        print(f"pid {pid}: GPU của game {busy:.0f}%, lần gửi lệnh GPU cuối {age:.1f} giây trước")
        if age > 5 and u2 >= 90:
            verdict.append("GPU KẸT: game ngừng gửi lệnh nhưng GPU vẫn 90%+ (gói lệnh không bao giờ xong)."
                           " Lỗi tầng DXMT/shader.")
        elif age > 5:
            verdict.append("Game ngừng gửi lệnh GPU, GPU rảnh: luồng vẽ đang chờ/bế tắc trên CPU.")

    if games and not a.no_sample:
        os.makedirs(LOG_DIR, exist_ok=True)
        out = os.path.join(LOG_DIR, f"{exe.rsplit('.', 1)[0]}-probe-{time.strftime('%Y%m%d-%H%M%S')}.sample.txt")
        sh("/usr/bin/sample", str(games[0]), str(a.secs), "-file", out, timeout=a.secs + 60)
        if os.path.exists(out):
            hits = stuck_threads(open(out, errors="replace").read())
            print(f"\nsample: {out}")
            for h in hits:
                print(f"  luồng chờ GPU suốt thời gian lấy mẫu: {h}")
            if hits and not verdict:
                verdict.append("Có luồng chờ GPU suốt thời gian lấy mẫu: nghi GPU kẹt, đo lại sau 10 giây.")

    # DXMT configuration and shader cache.
    if game_dir:
        conf = os.path.join(game_dir, "dxmt.conf")
        print(f"\nThư mục game: {game_dir}")
        if os.path.exists(conf):
            body = [l for l in open(conf, errors="replace").read().splitlines() if l.strip()]
            print("dxmt.conf: " + " | ".join(body))
        else:
            print("dxmt.conf: chưa có")
    cache = os.path.join(sh("getconf", "DARWIN_USER_CACHE_DIR").strip(), "dxmt", a.exe)
    if os.path.isdir(cache):
        files = sorted(f for f in os.listdir(cache) if f.startswith("shaders_") and f.endswith(".db"))
        print(f"cache shader DXMT: {', '.join(files) or 'trống'}  ({cache})")

    # Processes still running in the game directory that are not the game (anti-cheat, leftover launcher).
    if game_dir:
        others = [p for p in procs if p not in games and cwd_of(p) == game_dir]
        for p in others:
            info = ps_info(p)
            if info:
                print(f"cùng thư mục game: pid {p} CPU {info['cpu']:.0f}%  {info['cmd']}")

    print("\nKết luận: " + (" ".join(verdict) if verdict else
          "không thấy dấu hiệu treo. Đo FPS bằng MTL_HUD_ENABLED=1 nếu cần."))


if __name__ == "__main__":
    sys.exit(main())
