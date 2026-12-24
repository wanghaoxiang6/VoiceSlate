from __future__ import annotations

import argparse
import json
import sys
from dataclasses import dataclass
from http import HTTPStatus
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from typing import Any

import numpy as np
from resemblyzer import VoiceEncoder, preprocess_wav


encoder: VoiceEncoder | None = None


def get_encoder() -> VoiceEncoder:
    global encoder
    if encoder is None:
        encoder = VoiceEncoder()
    return encoder


def embed_paths(paths: list[Path]) -> np.ndarray:
    embeddings: list[np.ndarray] = []
    model = get_encoder()
    for path in paths:
        wav = preprocess_wav(path)
        if wav.size == 0:
            continue
        embeddings.append(model.embed_utterance(wav))
    if not embeddings:
        raise ValueError("No usable audio samples were found.")
    return np.mean(np.vstack(embeddings), axis=0)


def cosine_similarity(left: np.ndarray, right: np.ndarray) -> float:
    left_norm = np.linalg.norm(left)
    right_norm = np.linalg.norm(right)
    if left_norm == 0 or right_norm == 0:
        return 0.0
    return float(np.dot(left, right) / (left_norm * right_norm))


@dataclass
class EnrollPayload:
    profile_id: str
    sample_paths: list[str]
    embedding_path: str


@dataclass
class VerifyPayload:
    profile_id: str
    embedding_path: str
    audio_path: str
    threshold: float


class Handler(BaseHTTPRequestHandler):
    server_version = "VoiceSlateVoiceprint/0.1"

    def do_GET(self) -> None:
        if self.path == "/health":
            self._write_json(
                HTTPStatus.OK,
                {
                    "status": "ok",
                    "encoder": "resemblyzer",
                },
            )
            return
        self._write_json(HTTPStatus.NOT_FOUND, {"error": "not_found"})

    def do_POST(self) -> None:
        try:
            length = int(self.headers.get("Content-Length", "0"))
            payload = json.loads(self.rfile.read(length) or b"{}")
        except Exception as exc:  # noqa: BLE001
            self._write_json(HTTPStatus.BAD_REQUEST, {"error": f"invalid_json: {exc}"})
            return

        try:
            if self.path == "/v1/enroll":
                self._handle_enroll(payload)
                return
            if self.path == "/v1/verify":
                self._handle_verify(payload)
                return
        except Exception as exc:  # noqa: BLE001
            self._write_json(HTTPStatus.INTERNAL_SERVER_ERROR, {"error": str(exc)})
            return

        self._write_json(HTTPStatus.NOT_FOUND, {"error": "not_found"})

    def _handle_enroll(self, payload: dict[str, Any]) -> None:
        request = EnrollPayload(
            profile_id=str(payload.get("profile_id", "")).strip(),
            sample_paths=[str(path) for path in payload.get("sample_paths", [])],
            embedding_path=str(payload.get("embedding_path", "")).strip(),
        )
        if not request.profile_id or not request.sample_paths or not request.embedding_path:
            self._write_json(HTTPStatus.BAD_REQUEST, {"error": "missing_enroll_fields"})
            return

        sample_paths = [Path(path) for path in request.sample_paths]
        embedding = embed_paths(sample_paths)
        output_path = Path(request.embedding_path)
        output_path.parent.mkdir(parents=True, exist_ok=True)
        output_path.write_text(
            json.dumps(
                {
                    "profile_id": request.profile_id,
                    "embedding": embedding.tolist(),
                    "sample_count": len(sample_paths),
                }
            ),
            encoding="utf-8",
        )
        self._write_json(
            HTTPStatus.OK,
            {
                "status": "ready",
                "profile_id": request.profile_id,
                "sample_count": len(sample_paths),
            },
        )

    def _handle_verify(self, payload: dict[str, Any]) -> None:
        request = VerifyPayload(
            profile_id=str(payload.get("profile_id", "")).strip(),
            embedding_path=str(payload.get("embedding_path", "")).strip(),
            audio_path=str(payload.get("audio_path", "")).strip(),
            threshold=float(payload.get("threshold", 0.72)),
        )
        if not request.profile_id or not request.embedding_path or not request.audio_path:
            self._write_json(HTTPStatus.BAD_REQUEST, {"error": "missing_verify_fields"})
            return

        stored = json.loads(Path(request.embedding_path).read_text(encoding="utf-8"))
        reference = np.asarray(stored["embedding"], dtype=np.float32)
        current = embed_paths([Path(request.audio_path)])
        score = cosine_similarity(reference, current)
        self._write_json(
            HTTPStatus.OK,
            {
                "profile_id": request.profile_id,
                "matched": score >= request.threshold,
                "score": score,
                "message": None,
            },
        )

    def log_message(self, fmt: str, *args: Any) -> None:
        return

    def _write_json(self, status: HTTPStatus, payload: dict[str, Any]) -> None:
        body = json.dumps(payload).encode("utf-8")
        self.send_response(status.value)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--serve", action="store_true")
    parser.add_argument("--port", type=int, default=8788)
    args = parser.parse_args(argv)

    if not args.serve:
        parser.error("Only --serve mode is supported.")

    get_encoder()
    server = ThreadingHTTPServer(("127.0.0.1", args.port), Handler)
    server.serve_forever()
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
