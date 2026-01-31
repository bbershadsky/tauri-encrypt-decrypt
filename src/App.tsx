import { useState, useCallback } from "react";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import "./App.css";

const MAX_DROP_SIZE_MB = 50;

interface SplitResult {
  output_dir: string;
  key_path: string;
  chunk_count: number;
}

interface MergeResult {
  output_file: string;
}

function App() {
  const [status, setStatus] = useState<"idle" | "working" | "done" | "error">("idle");
  const [message, setMessage] = useState("");
  const [result, setResult] = useState<SplitResult | null>(null);
  const [mergeResult, setMergeResult] = useState<MergeResult | null>(null);
  const [chunkSizeMb, setChunkSizeMb] = useState(10);
  const [isDragging, setIsDragging] = useState(false);
  const [mode, setMode] = useState<"split" | "merge">("split");

  const runSplit = useCallback(
    async (filePath: string) => {
      setStatus("working");
      setMessage("Splitting and encrypting…");
      setResult(null);
      try {
        const res = await invoke<SplitResult>("split_and_encrypt", {
          filePath,
          options: { chunk_size_mb: chunkSizeMb },
        });
        setResult(res);
        setStatus("done");
        setMessage(`Done. Created ${res.chunk_count} chunks.`);
      } catch (e) {
        setStatus("error");
        setMessage(String(e));
      }
    },
    [chunkSizeMb]
  );

  const runSplitFromBytes = useCallback(
    async (file: File) => {
      setStatus("working");
      setMessage("Reading and processing…");
      setResult(null);
      try {
        const base64 = await new Promise<string>((resolve, reject) => {
          const reader = new FileReader();
          reader.onload = () => {
            const dataUrl = reader.result as string;
            const base64Part = dataUrl.split(",", 2)[1];
            resolve(base64Part ?? "");
          };
          reader.onerror = () => reject(reader.error);
          reader.readAsDataURL(file);
        });
        const res = await invoke<SplitResult>("split_and_encrypt_from_bytes", {
          fileBase64: base64,
          filename: file.name,
          options: { chunk_size_mb: chunkSizeMb },
        });
        setResult(res);
        setStatus("done");
        setMessage(`Done. Created ${res.chunk_count} chunks.`);
      } catch (e) {
        setStatus("error");
        setMessage(String(e));
      }
    },
    [chunkSizeMb]
  );

  const handleSelectFile = useCallback(async () => {
    const selected = await open({
      multiple: false,
      directory: false,
    });
    if (selected === null || Array.isArray(selected)) return;
    await runSplit(selected);
  }, [runSplit]);

  const handleDrop = useCallback(
    async (e: React.DragEvent) => {
      e.preventDefault();
      setIsDragging(false);
      const item = e.dataTransfer.files[0];
      if (!item) return;
      const file = item;
      if (file.size > MAX_DROP_SIZE_MB * 1024 * 1024) {
        setStatus("error");
        setMessage(`File too large for drop (max ${MAX_DROP_SIZE_MB} MB). Use "Select file" instead.`);
        return;
      }
      await runSplitFromBytes(file);
    },
    [runSplitFromBytes]
  );

  const handleDragOver = useCallback((e: React.DragEvent) => {
    e.preventDefault();
    e.stopPropagation();
    setIsDragging(true);
  }, []);

  const handleDragLeave = useCallback((e: React.DragEvent) => {
    e.preventDefault();
    e.stopPropagation();
    setIsDragging(false);
  }, []);

  const handleMergeDecrypt = useCallback(async () => {
    const chunkDir = await open({
      directory: true,
      multiple: false,
    });
    if (chunkDir === null || Array.isArray(chunkDir)) return;

    const keyFile = await open({
      directory: false,
      multiple: false,
    });
    if (keyFile === null || Array.isArray(keyFile)) return;

    setStatus("working");
    setMessage("Merging and decrypting…");
    setMergeResult(null);
    setResult(null);
    try {
      const res = await invoke<MergeResult>("merge_and_decrypt", {
        args: {
          chunkDirPath: chunkDir,
          keyPath: keyFile,
        },
      });
      setMergeResult(res);
      setStatus("done");
      setMessage("Decryption complete.");
    } catch (e) {
      setStatus("error");
      setMessage(String(e));
    }
  }, []);

  return (
    <main className="container">
      <h1>Split & Encrypt</h1>
      <p className="subtitle">
        Split files into encrypted chunks, or merge chunks back with your key.
      </p>

      <div className="mode-tabs">
        <button
          type="button"
          className={mode === "split" ? "mode-tab mode-tab--active" : "mode-tab"}
          onClick={() => { setMode("split"); setStatus("idle"); setMessage(""); setMergeResult(null); }}
        >
          Split & Encrypt
        </button>
        <button
          type="button"
          className={mode === "merge" ? "mode-tab mode-tab--active" : "mode-tab"}
          onClick={() => { setMode("merge"); setStatus("idle"); setMessage(""); setResult(null); }}
        >
          Merge & Decrypt
        </button>
      </div>

      {mode === "merge" ? (
        <div className="merge-section">
          <p className="merge-hint">
            Select the chunk folder (e.g. <code>file-data_2025-11-26 16-40-46.mp4</code>), then the key file.
          </p>
          <button
            type="button"
            className="merge-button"
            onClick={handleMergeDecrypt}
            disabled={status === "working"}
          >
            {status === "working" ? "Merging & decrypting…" : "Select folder & key → Merge & Decrypt"}
          </button>
          {status === "done" && mergeResult && (
            <div className="result result--success">
              <p>{message}</p>
              <p>Output file: <code>{mergeResult.output_file}</code></p>
            </div>
          )}
          {status === "error" && mode === "merge" && (
            <div className="result result--error">
              <p>{message}</p>
            </div>
          )}
        </div>
      ) : (
        <>
      <div className="options-row">
        <label>
          Chunk size (MB):
          <input
            type="number"
            min={1}
            max={500}
            value={chunkSizeMb}
            onChange={(e) => setChunkSizeMb(Number(e.target.value) || 10)}
            disabled={status === "working"}
          />
        </label>
      </div>

      <div
        className={`dropzone ${isDragging ? "dropzone--active" : ""} ${status === "working" ? "dropzone--disabled" : ""}`}
        onDrop={handleDrop}
        onDragOver={handleDragOver}
        onDragLeave={handleDragLeave}
        onClick={status === "working" ? undefined : handleSelectFile}
      >
        {status === "working" ? (
          <span className="dropzone-text">Splitting & encrypting…</span>
        ) : (
          <>
            <span className="dropzone-text">Drop a file here</span>
            <span className="dropzone-sub">or click to browse</span>
          </>
        )}
      </div>

      {status === "done" && result && mode === "split" && (
        <div className="result result--success">
          <p>{message}</p>
          <ul>
            <li>Output: <code>{result.output_dir}</code></li>
            <li>Key file: <code>{result.key_path}</code></li>
          </ul>
          <p className="result-warning">Keep the key file safe; you need it to merge and decrypt.</p>
        </div>
      )}

      {status === "error" && mode === "split" && (
        <div className="result result--error">
          <p>{message}</p>
        </div>
      )}
        </>
      )}
    </main>
  );
}

export default App;
