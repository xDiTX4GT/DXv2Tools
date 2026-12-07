import { API_URL } from "../config";
import { useEffect, useState } from "react";

const getFriendlyErrorMessage = (status: number): string => {
  if (status === 400) {
    return "Invalid Depot ID or Manifest ID. Please check your input.";
  }

  if (status === 401 || status === 403) {
    return "Your API key is invalid or has expired. Please get a new key and try again.";
  }

  if (status === 404) {
    return "Manifest not found. Please double-check the Depot ID and Manifest ID.";
  }

  if (status === 429) {
    return "Too many requests. Please wait a moment before trying again.";
  }

  if (status >= 500) {
    return "The server is temporarily unavailable. Please try again in a few moments.";
  }

  return "Download failed. Please check your details and try again.";
};

export default function DepotPage() {
  const [depotId, setDepotId] = useState("");
  const [manifestId, setManifestId] = useState("");
  const [apiKey, setApiKey] = useState("");
  const [loading, setLoading] = useState(false);
  const [message, setMessage] = useState("");

  useEffect(() => {
    const savedKey = localStorage.getItem("depot_api_key");

    if (savedKey) {
      setApiKey(savedKey);
    }
  }, []);

  const handleApiKeyChange = (value: string) => {
    setApiKey(value);
    localStorage.setItem("depot_api_key", value);
  };

  const handleDownload = async () => {
    if (!depotId || !manifestId || !apiKey) {
      setMessage("All fields must be filled in.");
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
        // Keep the raw backend response out of the UI: log it for debugging
        // and show a user-friendly message based on the status code instead.
        const rawError = await response.text().catch(() => "");
        console.error(
          `Depot download failed (${response.status}):`,
          rawError
        );

        throw new Error(getFriendlyErrorMessage(response.status));
      }

      const blob = await response.blob();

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

      const url = window.URL.createObjectURL(blob);
      const link = document.createElement("a");

      link.href = url;
      link.download = filename;

      document.body.appendChild(link);
      link.click();
      link.remove();

      window.URL.revokeObjectURL(url);

      setMessage("Download successful!");
    } catch (error) {
      console.error("Depot download error:", error);

      if (error instanceof TypeError) {
        // fetch() rejects with TypeError on network/CORS failures.
        setMessage(
          "Unable to connect to the server. Please check your connection and try again."
        );
      } else {
        setMessage(
          error instanceof Error
            ? error.message
            : "An error occurred while downloading. Please try again."
        );
      }
    } finally {
      setLoading(false);
    }
  };

  const inputStyle = {
    width: "100%",
    background: "rgba(26,29,39,0.8)",
    border: "1.5px solid rgba(42,45,62,0.8)",
    borderRadius: 12,
    padding: "15px 16px",
    fontSize: 15,
    color: "#FAFAFA",
    outline: "none",
    transition: "border-color 0.2s",
  };

  const labelStyle: React.CSSProperties = {
    fontSize: 10,
    fontWeight: 600,
    letterSpacing: "0.08em",
    textTransform: "uppercase",
    color: "#9CA3AF",
    marginBottom: 8,
    display: "block",
  };

  const success = message === "Download successful!";
  const isError = message !== "" && !success;

  return (
    <div style={{
      paddingTop: 64,
      minHeight: "100vh",
      display: "flex",
      flexDirection: "column",
    }}>
      <div style={{
        width: "100%",
        padding: "30px 24px 0px",
        textAlign: "center",
      }}>
        <h1 style={{ fontSize: "clamp(24px, 4vw, 36px)", fontWeight: 700, color: "#FFFFFF", letterSpacing: "-0.02em", marginBottom: 10 }}>
          Depot Downloader
        </h1>
        <p style={{ fontSize: 15, color: "#9CA3AF", maxWidth: 480, margin: "0 auto" }}>
          Download the manifest using the Steam Manifest API
        </p>
      </div>

      <div style={{ width: "100%", maxWidth: 600, margin: "0 auto", padding: "48px 24px 80px" }}>
        <div style={{
          background: "rgba(17,24,39,0.7)",
          border: "1.5px solid rgba(42,45,62,0.8)",
          borderRadius: 16,
          padding: 24,
          display: "flex",
          flexDirection: "column",
          gap: 18,
        }}>

          <a style={{ marginTop: 8, fontSize: 12, textAlign: "center", color: "#9CA3AF" }}>
            Get Depot ID & ManifestID on SteamDB <a href="https://steamdb.info" target="_blank" rel="noopener noreferrer" style={{color: "#A855F7",fontWeight: 600,textDecoration: "none",}}>SteamDB</a>.
          </a>

          <div>
            <label style={labelStyle}>Depot ID</label>
            <input
              type="text"
              inputMode="numeric"
              value={depotId}
              onChange={(e) => setDepotId(e.target.value.replace(/\D/g, ""))}
              placeholder="Enter Depot ID"
              style={inputStyle}
              onFocus={(e) => (e.currentTarget.style.borderColor = "#A855F7")}
              onBlur={(e) => (e.currentTarget.style.borderColor = "rgba(42,45,62,0.8)")}
            />
          </div>

          <div>
            <label style={labelStyle}>ManifestID</label>
            <input
              type="text"
              inputMode="numeric"
              value={manifestId}
              onChange={(e) => setManifestId(e.target.value.replace(/\D/g, ""))}
              placeholder="Enter Manifest ID"
              style={inputStyle}
              onFocus={(e) => (e.currentTarget.style.borderColor = "#A855F7")}
              onBlur={(e) => (e.currentTarget.style.borderColor = "rgba(42,45,62,0.8)")}
            />
          </div>

          <div>
            <label style={labelStyle}>API Key</label>
            <input
              type="password"
              value={apiKey}
              onChange={(e) => handleApiKeyChange(e.target.value)}
              placeholder="Enter Depot API Key"
              style={inputStyle}
              onFocus={(e) => (e.currentTarget.style.borderColor = "#A855F7")}
              onBlur={(e) => (e.currentTarget.style.borderColor = "rgba(42,45,62,0.8)")}
            />
            <p style={{ marginTop: 8, fontSize: 12, color: "#9CA3AF" }}>
              Get an API key from <a href="https://manifesthub2.filegear-sg.me" target="_blank" rel="noopener noreferrer" style={{color: "#A855F7",fontWeight: 600,textDecoration: "none",}}>HERE</a>. (Valid for 24 hours.)
            </p>
          </div>

          <button
            onClick={handleDownload}
            disabled={loading}
            style={{
              width: "100%",
              display: "flex",
              alignItems: "center",
              justifyContent: "center",
              gap: 8,
              border: "none",
              borderRadius: 10,
              padding: "14px",
              fontSize: 14,
              fontWeight: 600,
              color: "#fff",
              background: loading ? "rgba(168,85,247,0.4)" : "#A855F7",
              cursor: loading ? "not-allowed" : "pointer",
              boxShadow: loading ? "none" : "0 4px 20px rgba(168,85,247,0.3)",
              transition: "background 0.15s ease",
            }}
            onMouseEnter={(e) => { if (!loading) e.currentTarget.style.background = "#9333EA"; }}
            onMouseLeave={(e) => { if (!loading) e.currentTarget.style.background = "#A855F7"; }}
          >
            {loading ? (
              <>
                <span style={{
                  width: 14, height: 14, border: "2px solid rgba(255,255,255,0.3)",
                  borderTopColor: "#fff", borderRadius: "50%",
                  animation: "spin 0.6s linear infinite", display: "inline-block",
                }} />
                <style>{`@keyframes spin { to { transform: rotate(360deg); } }`}</style>
                Downloading…
              </>
            ) : (
              <>
                <svg width="15" height="15" fill="none" stroke="currentColor" strokeWidth="2.2" viewBox="0 0 24 24">
                  <path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4" />
                  <polyline points="7 10 12 15 17 10" />
                  <line x1="12" y1="15" x2="12" y2="3" />
                </svg>
                Download Manifest
              </>
            )}
          </button>

          {message && (
            <p style={{
              fontSize: 13,
              textAlign: "center",
              color: success ? "#22C55E" : isError ? "#EF4444" : "#9CA3AF",
            }}>
              {success ? "✓ " : isError ? "✗ " : ""}{message}
            </p>
          )}

        </div>
      </div>
    </div>
  );
}
