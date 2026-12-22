"""Retrieve nearest documents for query vectors. Network and model weights are unnecessary.

The approved snapshot contains this script, corpus.npy and queries.npy.
Both matrices use float32 and share the same embedding dimension. Results
use zero-based row numbers so the controller can join text locally.
"""
import json
import os
from pathlib import Path
import sys

os.environ["PYTORCH_ENABLE_MPS_FALLBACK"] = "0"
import numpy as np
import torch


def accelerator():
    if sys.platform == "darwin" and torch.backends.mps.is_available():
        return "mps"
    if sys.platform == "linux" and torch.cuda.is_available():
        return "cuda"
    raise RuntimeError("This job requires a Metal or CUDA worker")


def load(name, max_rows):
    # Check the array header before allocating a GPU buffer.
    matrix = np.load(name, allow_pickle=False, mmap_mode="r")
    if (matrix.dtype != np.float32 or matrix.ndim != 2 or
            not 1 <= matrix.shape[0] <= max_rows or
            not 1 <= matrix.shape[1] <= 4096 or matrix.nbytes > 512 * 1024 * 1024):
        raise ValueError(f"Invalid float32 embedding matrix in {name}")
    return matrix


def vectors(matrix, device):
    batch = torch.from_numpy(np.array(matrix, copy=True, order="C")).to(device)
    norm = torch.linalg.vector_norm(batch, dim=1, keepdim=True)
    if not bool(torch.isfinite(norm).all()) or not bool((norm > 0).all()):
        raise ValueError("All vectors must have finite, nonzero length")
    return batch / norm


@torch.inference_mode()
def search(device, k):
    corpus = load("corpus.npy", 1_000_000)
    queries = load("queries.npy", 256)
    if corpus.shape[1] != queries.shape[1] or not 1 <= k <= min(10, len(corpus)):
        raise ValueError("Check equal dimensions and 1 <= k <= min(10, corpus rows)")
    query = vectors(queries, device)
    # Keep only the best k matches as each block leaves the GPU.
    best = [[] for _ in range(len(query))]
    for start in range(0, len(corpus), 4096):
        block = vectors(corpus[start:start + 4096], device)
        scores, indices = (query @ block.T).topk(min(k, len(block)), dim=1)
        for row, (values, ids) in enumerate(zip(scores.cpu().tolist(), indices.cpu().tolist())):
            best[row].extend((score, start + i) for score, i in zip(values, ids))
            best[row].sort(key=lambda pair: (-pair[0], pair[1]))
            del best[row][k:]
    return {"backend": device, "corpus_rows": len(corpus), "dimensions": corpus.shape[1],
            "k": k, "matches": [[{"row": i, "cosine": score} for score, i in hits] for hits in best]}


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("Pass the number of matches to return for each query")
    result = search(accelerator(), int(sys.argv[1]))
    path = Path(os.environ["SUNDANCER_OUTPUT_DIR"]) / "matches.json"
    path.write_text(json.dumps(result, allow_nan=False, separators=(",", ":")) + "\n", encoding="utf-8")
