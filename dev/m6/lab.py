"""Docker helpers for Sundancer's isolated acceptance labs."""
import subprocess
import time


def docker(*args, stdin=None, timeout=35, check=True):
    result = subprocess.run(["docker", *args], text=True, input=stdin,
                            capture_output=True, timeout=timeout)
    if check and result.returncode:
        raise RuntimeError(f"{args}: {result.stderr[-1024:]}")
    return result


def until(test, label, timeout=30):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        result = test()
        if result:
            return result
        time.sleep(0.25)
    raise AssertionError(f"Timeout waiting for {label}")
