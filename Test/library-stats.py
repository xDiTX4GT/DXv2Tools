import requests

file_url = "https://hubcapmanifest.com/api/library-stats"
headers = {
    "Cookie": "",
    "User-Agent": "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/159.0.0.0 Safari/537.36"
}   


response = requests.get(file_url, headers=headers)

data = response.json()

print(data) 