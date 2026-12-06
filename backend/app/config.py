import os
from dotenv import load_dotenv

BASE_DIR = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
dotenv_path = os.path.join(BASE_DIR, ".env")
load_dotenv(dotenv_path=dotenv_path)

def _int_env(name: str, default: int) -> int:
    try:
        return int(os.getenv(name, "") or default)
    except (TypeError, ValueError):
        return default


ALLOWED_ORIGINS = [origin.strip()for origin in os.getenv("ALLOWED_ORIGINS", "").split(",")if origin.strip()]
DATABASE_URL: str = os.getenv("DATABASE_URL")
# Testing only: force health checks to report the database as unreachable.
FORCE_DATABASE_DOWN = os.getenv("FORCE_DATABASE_DOWN", "1").strip().lower() in {
    "1",
    "true",
    "yes",
    "on",
}
ADMIN_API_KEY = os.getenv("ADMIN_API_KEY")
ADMIN_USERNAME = os.getenv("ADMIN_USERNAME")
ADMIN_PASSWORD = os.getenv("ADMIN_PASSWORD")

# DISCORD OAUTH2
DISCORD_CLIENT_ID = os.getenv("DISCORD_CLIENT_ID", "")
DISCORD_CLIENT_SECRET = os.getenv("DISCORD_CLIENT_SECRET", "")
DISCORD_REDIRECT_URI = os.getenv("DISCORD_REDIRECT_URI", "")
FRONTEND_URL = os.getenv("FRONTEND_URL", "http://localhost:5173")

DISCORD_AUTHORIZE_URL = "https://discord.com/oauth2/authorize"
DISCORD_TOKEN_URL = "https://discord.com/api/oauth2/token"
DISCORD_USER_URL = "https://discord.com/api/users/@me"
DISCORD_MEMBER_URL = "https://discord.com/api/users/@me/guilds/{guild_id}/member"

# DOWNLOAD LIMIT
DOWNLOAD_DAILY_LIMIT = _int_env("DOWNLOAD_DAILY_LIMIT", 3)
SESSION_TTL_DAYS = _int_env("SESSION_TTL_DAYS", 7)

HUBCAP_API = "https://hubcapmanifest.com/api/v1"
RYUU2_REFERER = "https://generator.ryuu.lol"
RYUU2_USAGE_URL= "https://generator.ryuu.lol/api/download_count/1191376767169085453"
RYUU2_USAGE_LIMIT = 50

# MANIFEST SOURCE
HUBCAP_MANIFEST_API = "https://hubcapmanifest.com/api/v1/manifest/{app_id}"
RYUU_MANIFEST_API = "https://generator.ryuu.lol/download?appid={app_id}&file_type=manifest"
MANIFESTHUB2_MANIFEST_API = "https://codeload.github.com/SSMGAlt/ManifestHub2/zip/refs/heads/{app_id}"

# DEPOT SOURCE
MANIFESTHUB2_DEPOT_API= "https://api.manifesthub2.filegear-sg.me/manifest?apikey={manifesthub2_depot_apikey}&depotid={depot_id}&manifestid={manifest_id}"
