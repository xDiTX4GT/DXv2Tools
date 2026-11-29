import httpx
from app.config import MANIFESTHUB2_DEPOT_API

async def stream_depot(
    url: str,
    headers: dict | None = None,
):
    client = httpx.AsyncClient(
        timeout=60,
        follow_redirects=True,
    )

    try:
        request = client.build_request(
            "GET",
            url,
            headers=headers,
        )

        response = await client.send(
            request,
            stream=True,
        )

        return client, response

    except Exception:
        await client.aclose()
        raise

async def download_manifesthub2_depot(manifesthub2_depot_apikey, depot_id: int, manifest_id: int):
    return await stream_depot(
        MANIFESTHUB2_DEPOT_API.format(manifesthub2_depot_apikey=manifesthub2_depot_apikey, depot_id=depot_id, manifest_id=manifest_id)
    )
