import os
from dotenv import load_dotenv

BASE_DIR = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
dotenv_path = os.path.join(BASE_DIR, ".env")
load_dotenv(dotenv_path=dotenv_path)

ALLOWED_ORIGINS = [origin.strip()for origin in os.getenv("ALLOWED_ORIGINS", "").split(",")if origin.strip()]
DATABASE_URL: str = os.getenv("DATABASE_URL")
ADMIN_API_KEY = os.getenv("ADMIN_API_KEY")
ADMIN_USERNAME = os.getenv("ADMIN_USERNAME")
ADMIN_PASSWORD = os.getenv("ADMIN_PASSWORD")

STEAM_API = "https://store.steampowered.com/api/appdetails"

HUBCAP_API = "https://hubcapmanifest.com/api/v1"
RYUU2_REFERER = "https://generator.ryuu.lol"

# MANIFEST SOURCE
HUBCAP_MANIFEST_API = "https://hubcapmanifest.com/api/v1/manifest/{app_id}"
RYUU_MANIFEST_API = "https://generator.ryuu.lol/download?appid={app_id}&file_type=manifest"
MANIFESTHUB2_MANIFEST_API = "https://codeload.github.com/SSMGAlt/ManifestHub2/zip/refs/heads/{app_id}"

# DEPOT SOURCE
MANIFESTHUB2_DEPOT_API= "https://api.manifesthub2.filegear-sg.me/manifest?apikey={manifesthub2_depot_apikey}&depotid={depot_id}&manifestid={manifest_id}"
