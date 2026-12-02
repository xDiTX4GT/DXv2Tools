import { useEffect, useState } from "react";
import { consumeAuthCallback, refreshUser } from "../auth";

const ERROR_MESSAGES: Record<string, string> = {
  access_denied: "You cancelled the Discord login.",
  invalid_state: "Your login session expired. Please try again.",
  missing_code: "Discord did not return an authorization code.",
  oauth_failed: "Could not complete the Discord login. Please try again.",
  not_in_guild:
    "You must be a member of the DXv2Tools Discord server before you can login and download manifests.",
};

function readCallbackError(): string | null {
  const callbackError = consumeAuthCallback();

  if (!callbackError) {
    return null;
  }

  return ERROR_MESSAGES[callbackError] ?? `Login failed: ${callbackError}`;
}

function goHome() {
  window.location.replace("/");
}

export default function AuthCallbackPage() {
  const [error] = useState<string | null>(readCallbackError);

  useEffect(() => {
    if (error) return;

    refreshUser().finally(goHome);
  }, [error]);

  return (
    <div
      style={{
        minHeight: "100vh",
        display: "flex",
        flexDirection: "column",
        alignItems: "center",
        justifyContent: "center",
        gap: 16,
        padding: 24,
        textAlign: "center",
      }}
    >
      {error ? (
        <>
          <p style={{ fontSize: 15, color: "#EF4444", maxWidth: 420 }}>{error}</p>
          <button
            type="button"
            onClick={goHome}
            style={{
              background: "#A855F7",
              color: "#fff",
              borderRadius: 10,
              padding: "12px 22px",
              fontSize: 14,
              fontWeight: 600,
            }}
          >
            Back to home
          </button>
        </>
      ) : (
        <>
          <span
            style={{
              width: 28,
              height: 28,
              border: "3px solid rgba(168,85,247,0.25)",
              borderTopColor: "#A855F7",
              borderRadius: "50%",
              animation: "spin 0.7s linear infinite",
              display: "inline-block",
            }}
          />
          <style>{`@keyframes spin { to { transform: rotate(360deg); } }`}</style>
          <p style={{ fontSize: 15, color: "#9CA3AF" }}>Finishing Discord login…</p>
        </>
      )}
    </div>
  );
}
