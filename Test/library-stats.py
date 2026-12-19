import os
import requests
from dotenv import load_dotenv

load_dotenv()

HUBCAP_COOKIE = os.getenv("HUBCAP_COOKIE")

url = "https://hubcapmanifest.com/api/library-stats"
headers = {
    "Cookie": f"{HUBCAP_COOKIE}",
    "User-Agent": "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/159.0.0.0 Safari/537.36"
}   


response = requests.get(url, headers=headers)

data = response.json()

print(data) 