"""Compare a deterministic FP32 feed-forward block on Metal and CUDA.

Usage: python examples/accelerator.py BATCH
Darwin requires Metal (MPS), Linux requires CUDA. No model downloads.
"""
import hashlib
import json
import os
from pathlib import Path
import platform
import subprocess
import sys
from time import perf_counter

# Do not permit MPS operators to silently run on the CPU.
os.environ["PYTORCH_ENABLE_MPS_FALLBACK"] = "0"
import numpy as np
import torch

SEQUENCE = 64
WIDTH = 512
EXPANSION = 1024
MIN_SECONDS = 0.35
BLOCK = 8


def device():
    if sys.platform == "darwin" and torch.backends.mps.is_available():
        model = subprocess.check_output(["/usr/sbin/sysctl", "-n", "machdep.cpu.brand_string"],
                                        text=True).strip()
        return "mps", "Metal", model, torch.mps.synchronize
    if sys.platform == "linux" and torch.cuda.is_available():
        return "cuda", "CUDA", torch.cuda.get_device_name(0), torch.cuda.synchronize
    raise RuntimeError("This benchmark requires Metal on macOS or CUDA on Linux")


def inputs(batch):
    # Binary fractions from a fixed sequence of integers, independent of the
    # accelerator and framework RNG. Hash bytes before any device conversion.
    h = hashlib.sha256()
    matrices = []
    for i, shape in enumerate(((batch * SEQUENCE, WIDTH), (WIDTH, EXPANSION),
                               (EXPANSION, WIDTH))):
        indices = np.arange(shape[0] * shape[1], dtype="<i8")
        raw = ((indices * (137 + i * 4) + indices // 17 + 31 * i) % 127 - 63)
        array = (raw.astype("<f4") / 2048).reshape(shape)
        h.update(array.tobytes())
        matrices.append(torch.from_numpy(array))
    return matrices, h.hexdigest()


@torch.inference_mode()
def run(batch):
    backend, label, hardware, sync = device()
    torch.set_num_threads(1)
    torch.set_float32_matmul_precision("highest")
    cpu, fingerprint = inputs(batch)
    x, up, down = (m.to(backend) for m in cpu)

    def forward():
        return torch.relu(x @ up) @ down

    # Warm up and check a single row against an untimed CPU reference.
    for _ in range(5):
        result = forward()
    sync()
    if result.device.type != backend:
        raise RuntimeError("unexpected output device")
    reference = torch.relu(cpu[0][:1] @ cpu[1]) @ cpu[2]
    torch.testing.assert_close(result[:1].cpu(), reference, rtol=1e-3, atol=1e-5)
    iterations = 0
    start = perf_counter()
    while True:
        for _ in range(BLOCK):
            result = forward()
        sync()
        iterations += BLOCK
        elapsed = perf_counter() - start
        if elapsed >= MIN_SECONDS:
            break

    return {
        "schema": "sundancer.benchmark.v1",
        "task": os.getenv("SUNDANCER_TASK_ID", "standalone"),
        "attempt": os.getenv("SUNDANCER_ATTEMPT_ID", "standalone"),
        "args": [str(batch)],
        "backend": label,
        "hardware": hardware,
        "input": "sha256-" + fingerprint,
        "unit": "FFN positions/s",
        "throughput": batch * SEQUENCE * iterations / elapsed,
        "elapsed_seconds": elapsed,
        "iterations": iterations,
        "shape": [batch, SEQUENCE, WIDTH, EXPANSION],
        "workload": "linear-relu-linear-fp32-v1",
        "torch": str(torch.__version__),
        "numpy": np.__version__,
        "python": platform.python_version(),
        "os": platform.system() + " " + platform.release(),
        "cuda_build": torch.version.cuda,
        "checked_against_cpu": True,
    }


if __name__ == "__main__":
    if len(sys.argv) != 2 or sys.argv[1] not in {str(i) for i in range(1, 11)}:
        sys.exit("Usage: python accelerator.py BATCH (1 to 10)")
    data = json.dumps(run(int(sys.argv[1])), allow_nan=False)
    if "SUNDANCER_OUTPUT_DIR" in os.environ:
        (Path(os.environ["SUNDANCER_OUTPUT_DIR"]) / "benchmark.json").write_text(data + "\n")
    print(data)
