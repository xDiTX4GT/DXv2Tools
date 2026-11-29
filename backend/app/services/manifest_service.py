import httpx
from sqlalchemy.orm import Session
from app.services.authorization_service import get_hubcap_api_key, get_ryuu2_cookie
from app.config import HUBCAP_MANIFEST_API, MANIFESTHUB2_MANIFEST_API, RYUU_MANIFEST_API, RYUU2_REFERER

async def stream_manifest(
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

async def download_hubcap_manifest(db: Session, app_id: int):
    hubcap_api_key = get_hubcap_api_key(db)

    if not hubcap_api_key:
        raise ValueError("Hubcap API key is not configured.")

    return await stream_manifest(
        HUBCAP_MANIFEST_API.format(app_id=app_id),
        headers={
            "Authorization": f"Bearer {hubcap_api_key}",
            "Accept": "application/zip, application/octet-stream, */*",
        },
    )

async def download_ryuu_manifest(db: Session, app_id: int):
    ryuu2_cookie = get_ryuu2_cookie(db)

    if not ryuu2_cookie:
        raise ValueError("ryuu cookie is not configured.")

    return await stream_manifest(
        RYUU_MANIFEST_API.format(app_id=app_id),
        headers={
            "Cookie": ryuu2_cookie,
            "Referer": RYUU2_REFERER,
        },
    )

async def download_manifesthub2_manifest(app_id: int):
    return await stream_manifest(
        MANIFESTHUB2_MANIFEST_API.format(app_id=app_id),
        headers={
            "Accept": "application/zip, application/octet-stream, */*",
        },
    )


async def download_manifest(db: Session, app_id: int, source: str):
    if source == "ManifestHub2":
        return await download_manifesthub2_manifest(app_id)

    if source == "ryuu":
        return await download_ryuu_manifest(db, app_id)

    return await download_hubcap_manifest(db, app_id)
