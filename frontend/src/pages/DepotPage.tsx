import { API_URL } from "../config";
import { useEffect, useState } from "react";

export default function DepotPage() {
  const [depotId, setDepotId] = useState("");
  const [manifestId, setManifestId] = useState("");
  const [apiKey, setApiKey] = useState("");
  const [loading, setLoading] = useState(false);
  const [message, setMessage] = useState("");

  // Load API Key dari localStorage
  useEffect(() => {
    const savedKey = localStorage.getItem("depot_api_key");

    if (savedKey) {
      setApiKey(savedKey);
    }
  }, []);

  // Simpan API Key otomatis
  const handleApiKeyChange = (value: string) => {
    setApiKey(value);
    localStorage.setItem("depot_api_key", value);
  };

  const handleDownload = async () => {
    if (!depotId || !manifestId || !apiKey) {
      setMessage("Semua field wajib diisi.");
      return;
    }

    setLoading(true);
    setMessage("");

    try {
      const response = await fetch(
        `${API_URL}/api/depot/${encodeURIComponent(depotId)}/${encodeURIComponent(manifestId)}`,
        {
          method: "GET",
          headers: {
            "manifesthub2-depot-apikey": apiKey,
          },
        }
      );

      if (!response.ok) {
        const errorText = await response.text();
        throw new Error(
          errorText || `HTTP Error: ${response.status}`
        );
      }

      // Ambil file dari response
      const blob = await response.blob();

      // Ambil nama file dari Content-Disposition
      const disposition = response.headers.get("Content-Disposition");

      let filename = `${depotId}_${manifestId}.manifest`;

      if (disposition) {
        const match =
          disposition.match(/filename\*=UTF-8''([^;]+)/i) ||
          disposition.match(/filename="?([^"]+)"?/i);

        if (match) {
          filename = decodeURIComponent(match[1].replace(/"/g, ""));
        }
      }

      // Trigger download
      const url = window.URL.createObjectURL(blob);
      const link = document.createElement("a");

      link.href = url;
      link.download = filename;

      document.body.appendChild(link);
      link.click();
      link.remove();

      window.URL.revokeObjectURL(url);

      setMessage("Download berhasil!");
    } catch (error) {
      setMessage(
        error instanceof Error
          ? error.message
          : "Terjadi kesalahan saat download."
      );
    } finally {
      setLoading(false);
    }
  };

  return (
    <div className="min-h-screen bg-gray-950 flex items-center justify-center p-4">
      <div className="w-full max-w-md rounded-2xl border border-gray-800 bg-gray-900 p-6 shadow-xl">

        <div className="mb-6">
          <h1 className="text-2xl font-bold text-white">
            Depot Downloader
          </h1>
          <p className="mt-1 text-sm text-gray-400">
            Download manifest menggunakan Depot API.
          </p>
        </div>

        <div className="space-y-4">

          <div>
            <label className="mb-2 block text-sm text-gray-300">
              Depot ID
            </label>
            <input
              type="number"
              value={depotId}
              onChange={(e) => setDepotId(e.target.value)}
              placeholder="Enter Depot ID"
              className="w-full rounded-lg border border-gray-700 bg-gray-800 px-4 py-3 text-white outline-none focus:border-blue-500"
            />
          </div>

          <div>
            <label className="mb-2 block text-sm text-gray-300">
              Manifest ID
            </label>
            <input
              type="number"
              value={manifestId}
              onChange={(e) => setManifestId(e.target.value)}
              placeholder="Enter Manifest ID"
              className="w-full rounded-lg border border-gray-700 bg-gray-800 px-4 py-3 text-white outline-none focus:border-blue-500"
            />
          </div>

          <div>
            <label className="mb-2 block text-sm text-gray-300">
              Depot API Key
            </label>
            <input
              type="password"
              value={apiKey}
              onChange={(e) => handleApiKeyChange(e.target.value)}
              placeholder="Enter Depot API Key"
              className="w-full rounded-lg border border-gray-700 bg-gray-800 px-4 py-3 text-white outline-none focus:border-blue-500"
            />
            <p className="mt-1 text-xs text-gray-500">
              API Key disimpan secara lokal di browser.
            </p>
          </div>

          <button
            onClick={handleDownload}
            disabled={loading}
            className="w-full rounded-lg bg-blue-600 py-3 font-semibold text-white transition hover:bg-blue-700 disabled:cursor-not-allowed disabled:opacity-50"
          >
            {loading ? "Downloading..." : "Download Manifest"}
          </button>

          {message && (
            <div className="rounded-lg bg-gray-800 p-3 text-sm text-gray-300">
              {message}
            </div>
          )}

        </div>
      </div>
    </div>
  );
}
