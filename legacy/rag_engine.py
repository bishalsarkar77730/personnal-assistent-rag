"""
3-Layer Vector RAG Engine
=========================

Layer 1  live      web_*.txt          6-hour TTL   (on-demand web results)
Layer 2  frequent  freq_*.txt         48-hour TTL  (daily-update sources)
Layer 3  static    everything else    no TTL       (core personal knowledge)

Strategy A — Incremental Hash Upsert
  Each chunk is fingerprinted with MD5. On re-index, only chunks whose
  hash changed are re-embedded and upserted. Unchanged chunks are skipped,
  making repeated indexing nearly instant.

Falls back to BM25 automatically if ChromaDB is not installed.
"""

import os
import re
import hashlib
import shutil
from datetime import datetime

# ── Layer configuration ───────────────────────────────────────────────────────
_LAYERS = {
    "live":     {"ttl_hours": 6},    # web_*.txt  — expires after 6 h
    "frequent": {"ttl_hours": 48},   # freq_*.txt — expires after 48 h
    "static":   {"ttl_hours": None}, # everything else — never expires
}

def _fname_to_layer(fname: str) -> str:
    if fname.startswith("web_"):
        return "live"
    if fname.startswith("freq_"):
        return "frequent"
    return "static"


class RAGEngine:
    # Cosine distance (ChromaDB: 1 - similarity). Lower = more similar.
    # Below this threshold → local answer is confident enough, skip web search.
    CONFIDENCE_VECTOR = 0.55
    CONFIDENCE_BM25   = 1.5   # BM25 score; higher = more similar

    def __init__(self, knowledge_dir=None, db_path=None):
        self.knowledge_dir = knowledge_dir or os.path.join(
            os.path.dirname(os.path.abspath(__file__)), "knowledge"
        )
        self.db_path = db_path or os.path.join(
            os.path.dirname(os.path.abspath(__file__)), "vector_db"
        )
        os.makedirs(self.knowledge_dir, exist_ok=True)
        os.makedirs(self.db_path, exist_ok=True)

        self._vec = self._init_chroma()
        if not self._vec:
            print("[RAG] ChromaDB unavailable — BM25 fallback active")
            self._bm25_chunks: list = []
            self._bm25_sources: list = []
            self._bm25 = None

        self._purge_expired()
        self.index()

    # ── ChromaDB setup ────────────────────────────────────────────────────────

    def _init_chroma(self) -> bool:
        try:
            import chromadb
            from chromadb.config import Settings
            self._chroma = chromadb.PersistentClient(
                path=self.db_path,
                settings=Settings(anonymized_telemetry=False),
            )
            self._cols = {
                layer: self._chroma.get_or_create_collection(
                    name=f"jarvis_{layer}",
                    metadata={"hnsw:space": "cosine"},
                )
                for layer in _LAYERS
            }
            print("[RAG] Vector DB initialised (ChromaDB + ONNX embeddings)")
            return True
        except ImportError:
            return False
        except Exception as e:
            print(f"[RAG] ChromaDB init error: {e}")
            return False

    # ── Text chunking ─────────────────────────────────────────────────────────

    @staticmethod
    def _chunk(text: str, size: int = 200, overlap: int = 30) -> list:
        words = text.split()
        out, step = [], max(1, size - overlap)
        for i in range(0, len(words), step):
            c = " ".join(words[i : i + size])
            if c.strip():
                out.append(c)
        return out

    @staticmethod
    def _md5(text: str) -> str:
        return hashlib.md5(text.encode()).hexdigest()

    # ── TTL purge — Layer 1 (6 h) and Layer 2 (48 h) ─────────────────────────

    def _purge_expired(self):
        if not self._vec:
            return
        now = datetime.now().timestamp()
        for layer, cfg in _LAYERS.items():
            if cfg["ttl_hours"] is None:
                continue
            cutoff = now - cfg["ttl_hours"] * 3600
            col = self._cols[layer]
            try:
                if col.count() == 0:
                    continue
                res = col.get(where={"ts": {"$lt": cutoff}})
                if res["ids"]:
                    col.delete(ids=res["ids"])
                    print(f"[RAG] Purged {len(res['ids'])} expired chunks "
                          f"from layer:{layer}")
            except Exception as e:
                print(f"[RAG] Purge error ({layer}): {e}")

    # ── Indexing — Strategy A: incremental MD5 hash upsert ───────────────────

    def index(self):
        """Scan knowledge/ and upsert only chunks whose content changed."""
        if self._vec:
            for fname in sorted(os.listdir(self.knowledge_dir)):
                if fname.lower().endswith((".txt", ".md")):
                    self._upsert_file(fname, _fname_to_layer(fname),
                                      incremental=True)
        else:
            self._rebuild_bm25()

    def _upsert_file(self, fname: str, layer: str, incremental: bool = True):
        path = os.path.join(self.knowledge_dir, fname)
        try:
            with open(path, "r", encoding="utf-8") as f:
                content = f.read()
        except Exception as e:
            print(f"[RAG] Cannot read {fname}: {e}")
            return

        chunks = self._chunk(content)
        col    = self._cols[layer]
        now    = datetime.now().timestamp()
        ids    = [f"{fname}::{i}" for i in range(len(chunks))]

        # Strategy A: fetch existing hashes, skip unchanged chunks
        hash_map: dict = {}
        if incremental:
            try:
                existing = col.get(ids=ids, include=["metadatas"])
                hash_map = {
                    eid: emeta.get("hash", "")
                    for eid, emeta in zip(existing["ids"], existing["metadatas"])
                }
            except Exception:
                pass

        new_ids, new_docs, new_metas = [], [], []
        for cid, chunk in zip(ids, chunks):
            h = self._md5(chunk)
            if hash_map.get(cid) == h:
                continue  # identical — skip embedding cost
            new_ids.append(cid)
            new_docs.append(chunk)
            new_metas.append({"source": fname, "hash": h,
                               "ts": now, "layer": layer})

        if new_ids:
            col.upsert(ids=new_ids, documents=new_docs, metadatas=new_metas)
            print(f"[RAG] Upserted {len(new_ids)}/{len(chunks)} chunks "
                  f"→ {layer} ({fname})")

    def _rebuild_bm25(self):
        try:
            from rank_bm25 import BM25Okapi
        except ImportError:
            print("[RAG] rank-bm25 not installed — RAG disabled")
            return
        self._bm25_chunks, self._bm25_sources = [], []
        for fname in sorted(os.listdir(self.knowledge_dir)):
            if not fname.lower().endswith((".txt", ".md")):
                continue
            path = os.path.join(self.knowledge_dir, fname)
            try:
                with open(path, "r", encoding="utf-8") as f:
                    content = f.read()
                for c in self._chunk(content):
                    self._bm25_chunks.append(c)
                    self._bm25_sources.append(fname)
            except Exception as e:
                print(f"[RAG] BM25 read error {fname}: {e}")
        if self._bm25_chunks:
            self._bm25 = BM25Okapi(
                [c.lower().split() for c in self._bm25_chunks]
            )

    # ── Retrieval ─────────────────────────────────────────────────────────────

    def retrieve(self, query: str, top_k: int = 4) -> list:
        return (self._query_vector(query, top_k)
                if self._vec else self._query_bm25(query, top_k))

    def _query_vector(self, query: str, top_k: int) -> list:
        priority = {"live": 0, "frequent": 1, "static": 2}
        results = []
        for layer, col in self._cols.items():
            if col.count() == 0:
                continue
            try:
                r = col.query(
                    query_texts=[query],
                    n_results=min(top_k, col.count()),
                    include=["documents", "distances", "metadatas"],
                )
                for doc, dist, meta in zip(
                    r["documents"][0], r["distances"][0], r["metadatas"][0]
                ):
                    results.append({
                        "text":     doc,
                        "distance": dist,
                        "layer":    layer,
                        "priority": priority[layer],
                        "source":   meta.get("source", ""),
                    })
            except Exception as e:
                print(f"[RAG] Query error ({layer}): {e}")

        # Best distance first; break ties by layer freshness (live wins)
        results.sort(key=lambda x: (round(x["distance"], 3), x["priority"]))
        return results[:top_k]

    def _query_bm25(self, query: str, top_k: int) -> list:
        if not self._bm25:
            return []
        scores = self._bm25.get_scores(query.lower().split())
        top = sorted(range(len(scores)),
                     key=lambda i: scores[i], reverse=True)[:top_k]
        return [
            {"text":     self._bm25_chunks[i],
             "distance": 1.0 / (scores[i] + 1e-9),
             "layer":    "static",
             "source":   self._bm25_sources[i]}
            for i in top if scores[i] > 0
        ]

    # ── Public API ────────────────────────────────────────────────────────────

    def is_confident(self, query: str) -> bool:
        results = self.retrieve(query, top_k=1)
        if not results:
            return False
        if self._vec:
            return results[0]["distance"] <= self.CONFIDENCE_VECTOR
        return results[0]["distance"] <= 1.0 / (self.CONFIDENCE_BM25 + 1e-9)

    def get_context(self, query: str) -> str:
        results = self.retrieve(query, top_k=3)
        return "\n---\n".join(r["text"] for r in results) if results else ""

    MEMORY_FILE = "learned_memories.txt"

    def learn_fact(self, fact: str) -> int:
        """
        Permanently learn a fact told by the user ("yaad rakho ...").
        Appends to the memories file (static layer — never expires) and
        re-indexes incrementally. Returns total memory count.
        """
        path = os.path.join(self.knowledge_dir, self.MEMORY_FILE)
        stamp = datetime.now().strftime("%d %B %Y, %I:%M %p")
        entry = f"[Memory saved on {stamp}] {fact.strip()}"
        with open(path, "a", encoding="utf-8") as f:
            f.write(entry + "\n\n")
        if self._vec:
            self._upsert_file(self.MEMORY_FILE, "static", incremental=True)
        else:
            self._rebuild_bm25()
        return self.memory_count()

    def memory_count(self) -> int:
        path = os.path.join(self.knowledge_dir, self.MEMORY_FILE)
        if not os.path.exists(path):
            return 0
        with open(path, "r", encoding="utf-8") as f:
            return sum(1 for line in f if line.strip().startswith("[Memory"))

    def recall_memories(self, query: str = "", limit: int = 5) -> list:
        """Return saved memories — most relevant to query, or most recent."""
        path = os.path.join(self.knowledge_dir, self.MEMORY_FILE)
        if not os.path.exists(path):
            return []
        with open(path, "r", encoding="utf-8") as f:
            memories = [ln.strip() for ln in f if ln.strip().startswith("[Memory")]
        if not query:
            return memories[-limit:]
        results = self.retrieve(query, top_k=limit)
        relevant = [r["text"] for r in results
                    if r.get("source") == self.MEMORY_FILE]
        return relevant or memories[-limit:]

    def save_web_result(self, query: str, content: str) -> str:
        """Save a web search result to the live layer and index immediately."""
        safe = re.sub(r"[^\w\s-]", "", query)[:40].strip().replace(" ", "_")
        fname = f"web_{safe}_{datetime.now().strftime('%Y%m%d_%H%M%S')}.txt"
        path = os.path.join(self.knowledge_dir, fname)
        with open(path, "w", encoding="utf-8") as f:
            f.write(content)
        if self._vec:
            self._upsert_file(fname, "live", incremental=False)
        else:
            self._rebuild_bm25()
        return fname

    def add_file(self, filepath: str) -> str:
        fname = os.path.basename(filepath)
        shutil.copy2(filepath, os.path.join(self.knowledge_dir, fname))
        layer = _fname_to_layer(fname)
        if self._vec:
            self._upsert_file(fname, layer, incremental=False)
        else:
            self._rebuild_bm25()
        return fname

    def file_list(self) -> list:
        return [
            f for f in os.listdir(self.knowledge_dir)
            if f.lower().endswith((".txt", ".md"))
        ]

    def chunk_count(self) -> int:
        if self._vec:
            return sum(col.count() for col in self._cols.values())
        return len(self._bm25_chunks)

    def get_layer_stats(self) -> dict:
        if self._vec:
            return {layer: col.count() for layer, col in self._cols.items()}
        return {"bm25_fallback": len(self._bm25_chunks)}
