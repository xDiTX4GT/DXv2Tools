import { useEffect, useSyncExternalStore } from "react";
import "./index.css";
import Navbar from "./components/Navbar";
import Footer from "./components/Footer";
import HomePage from "./pages/HomePage";
import ManifestPage from "./pages/ManifestPage";
import DepotPage from "./pages/DepotPage";
import FixesPage from "./pages/FixesPage";
import Admin from "./pages/AdminPage";
import Api from "./pages/ApiPage"
import AuthCallbackPage from "./pages/AuthCallbackPage";
import { isAuthCallbackLocation, refreshUser } from "./auth";
import { getPageFromPath, navigate } from "./router";

export default function App() {
  const currentPage = useSyncExternalStore(
    (onStoreChange) => {
      window.addEventListener("popstate", onStoreChange);
      window.addEventListener("router-navigate", onStoreChange);
      return () => {
        window.removeEventListener("popstate", onStoreChange);
        window.removeEventListener("router-navigate", onStoreChange);
      };
    },
    () => getPageFromPath(window.location.pathname),
  );

  useEffect(() => {
    refreshUser();
  }, []);

  const showAuthCallback = currentPage === 'auth' || isAuthCallbackLocation();

return (
    <>
      {showAuthCallback ? (
        <AuthCallbackPage />
      ) : currentPage === 'admin' ? (
        <Admin />
      ) : currentPage === 'api' ? (
        <Api />
      ) : (
        <>
          <Navbar currentPage={currentPage} onNavigate={navigate} />
          <main>
            {currentPage === 'home' && <HomePage onNavigate={navigate} />}
            {currentPage === 'manifest' && <ManifestPage />}
            {currentPage === 'depot' && <DepotPage />}
            {currentPage === 'fixes' && <FixesPage />}
          </main>
          <Footer />
        </>
      )}
    </>
  );
}
