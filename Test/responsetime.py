
import requests
import time
import statistics

# ==============================
# CONFIGURATION
# ==============================

API_1_NAME = "FastAPI"
API_1_URL = "https://dxv2tools.vercel.app/api/health"

API_2_NAME = "Rust API"
API_2_URL = "https://dxv2tools.vercel.app/rust-api/api/health"

TOTAL_REQUESTS = 10
TIMEOUT = 30


# ==============================
# TEST FUNCTION
# ==============================

def test_api(name, url):
    response_times = []
    failed_requests = 0

    print(f"\nTesting {name}")
    print(f"URL: {url}")
    print("-" * 50)

    for i in range(TOTAL_REQUESTS):
        try:
            start = time.perf_counter()

            response = requests.get(url, timeout=TIMEOUT)

            end = time.perf_counter()

            elapsed = (end - start) * 1000
            response_times.append(elapsed)

            print(
                f"[{i + 1}/{TOTAL_REQUESTS}] "
                f"Status: {response.status_code} | "
                f"Time: {elapsed:.2f} ms"
            )

        except requests.RequestException as e:
            failed_requests += 1
            print(f"[{i + 1}/{TOTAL_REQUESTS}] Error: {e}")

    return {
        "name": name,
        "url": url,
        "times": response_times,
        "failed": failed_requests
    }


# ==============================
# RUN TESTS
# ==============================

api_1 = test_api(API_1_NAME, API_1_URL)
api_2 = test_api(API_2_NAME, API_2_URL)


# ==============================
# COMPARISON RESULTS
# ==============================

def get_average(data):
    if data["times"]:
        return statistics.mean(data["times"])
    return None



def print_results(data):
    times = data["times"]

    print(f"\n{data['name']}")
    print("-" * 50)

    print(f"API URL             : {data['url']}")

    if not times:
        print(f"Successful Requests : 0")
        print(f"Failed Requests     : {data['failed']}")
        print("No successful requests.")
        return

    print(f"Successful Requests : {len(times)}")
    print(f"Failed Requests     : {data['failed']}")
    print(f"Average             : {statistics.mean(times):.2f} ms")
    print(f"Minimum             : {min(times):.2f} ms")
    print(f"Maximum             : {max(times):.2f} ms")
    print(f"Median              : {statistics.median(times):.2f} ms")

    if len(times) >= 2:
        print(f"Std Deviation       : {statistics.stdev(times):.2f} ms")


print("\n" + "=" * 50)
print("             API COMPARISON RESULTS")
print("=" * 50)

print_results(api_1)
print_results(api_2)


# ==============================
# WINNER
# ==============================

avg_1 = get_average(api_1)
avg_2 = get_average(api_2)

print("\n" + "=" * 50)
print("                  WINNER")
print("=" * 50)

if avg_1 is None and avg_2 is None:
    print("Both APIs failed.")

elif avg_1 is None:
    print(f"{API_2_NAME} is faster.")

elif avg_2 is None:
    print(f"{API_1_NAME} is faster.")

elif avg_1 < avg_2:
    difference = avg_2 - avg_1
    print(f"Winner: {API_1_NAME}")
    print(f"Faster by: {difference:.2f} ms")

elif avg_2 < avg_1:
    difference = avg_1 - avg_2
    print(f"Winner: {API_2_NAME}")
    print(f"Faster by: {difference:.2f} ms")

else:
    print("Both APIs have the same average response time.")
