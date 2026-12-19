import os
import requests
from dotenv import load_dotenv

load_dotenv()

RYUU_COOKIE = os.getenv("RYUU_COOKIE")

app_id=input("AppID: ")

file_url = f"https://generator.ryuu.lol/download?appid={app_id}&file_type=manifest"
page_url = "https://generator.ryuu.lol"
headers = {
    "Cookie": f"{RYUU_COOKIE}",
    "Referer": page_url
}

response = requests.get(file_url, headers=headers)

if response.status_code == 200:
    with open("downloaded_file.zip", "wb") as f:
        f.write(response.content)
    print("Download complete!")
else:
    print(f"Failed: {response.status_code} - {response.text}")
