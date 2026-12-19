import json
import os
import sys
import time

import requests

MANIFEST_API = "https://api.manifesthub2.filegear-sg.me/manifest"
OUTPUT_DIR = os.path.join(os.path.dirname(os.path.abspath(__file__)), "manifests")
CHUNK_SIZE = 1024 * 256
MAX_RETRIES = 5
RETRY_DELAY = 3
TIMEOUT = (30, 180)


def prompt(label, env_name):
    value = os.getenv(env_name, "").strip()
    if value:
        return value
    return input(f"{label}: ").strip()


def extract_error(text):
    try:
        data = json.loads(text)
        if isinstance(data, dict):
            for key in ("error", "message", "detail"):
                if data.get(key):
                    return str(data[key])
    except ValueError:
        pass
    return text.strip() or "unknown error"


def format_size(num_bytes):
    size = float(num_bytes)
    for unit in ("B", "KB", "MB", "GB"):
        if size < 1024 or unit == "GB":
            return f"{size:.2f} {unit}" if unit != "B" else f"{int(size)} B"
        size /= 1024
    return f"{size:.2f} GB"


def download_manifest(apikey, depotid, manifestid, output_dir=OUTPUT_DIR):
    os.makedirs(output_dir, exist_ok=True)
    output_path = os.path.join(output_dir, f"{depotid}_{manifestid}.manifest")
    params = {"apikey": apikey, "depotid": depotid, "manifestid": manifestid}
    last_error = None

    for attempt in range(1, MAX_RETRIES + 1):
        temp_path = output_path + ".part"
        try:
            with requests.get(
                MANIFEST_API,
                params=params,
                stream=True,
                timeout=TIMEOUT,
                headers={"Accept": "application/octet-stream, */*"},
            ) as response:
                if response.status_code != 200:
                    body = response.text[:300]
                    last_error = f"HTTP {response.status_code}: {extract_error(body)}"
                    if 400 <= response.status_code < 500 and response.status_code != 429:
                        break
                else:
                    content_type = response.headers.get("Content-Type", "").lower()
                    is_json = "application/json" in content_type or "text/" in content_type

                    downloaded = 0
                    with open(temp_path, "wb") as file:
                        for chunk in response.iter_content(chunk_size=CHUNK_SIZE):
                            if chunk:
                                file.write(chunk)
                                downloaded += len(chunk)

                    if downloaded == 0:
                        last_error = "Empty response received"
                    elif is_json:
                        with open(temp_path, "r", encoding="utf-8", errors="replace") as file:
                            body = file.read()[:300]
                        last_error = f"API error: {extract_error(body)}"
                    else:
                        os.replace(temp_path, output_path)
                        return output_path, downloaded
        except requests.RequestException as error:
            last_error = str(error)
        finally:
            if os.path.exists(temp_path):
                os.remove(temp_path)

        if attempt < MAX_RETRIES:
            print(f"  Attempt {attempt} failed: {last_error}")
            print(f"  Retrying in {RETRY_DELAY}s...")
            time.sleep(RETRY_DELAY)

    raise RuntimeError(last_error or "Unknown error")


def main():
    apikey = prompt("Your Api Key", "MANIFESTHUB_APIKEY")
    depotid = prompt("Depot ID", "MANIFESTHUB_DEPOTID")
    manifestid = prompt("Manifest ID", "MANIFESTHUB_MANIFESTID")

    if not apikey:
        print("Error: API key is required.", file=sys.stderr)
        return 1
    if not depotid.isdigit():
        print("Error: Depot ID must be numeric.", file=sys.stderr)
        return 1
    if not manifestid.isdigit():
        print("Error: Manifest ID must be numeric.", file=sys.stderr)
        return 1

    print(f"Downloading manifest {manifestid} for depot {depotid}...")

    try:
        path, size = download_manifest(apikey, depotid, manifestid)
    except RuntimeError as error:
        print(f"Failed: {error}", file=sys.stderr)
        return 1
    except KeyboardInterrupt:
        print("\nCancelled.", file=sys.stderr)
        return 130

    print(f"Download complete: {path} ({format_size(size)})")
    return 0


if __name__ == "__main__":
    sys.exit(main())
