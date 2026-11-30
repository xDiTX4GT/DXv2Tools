import httpx
from typing import Literal
from fastapi import APIRouter, Header, Depends, HTTPException, Query
from fastapi.responses import StreamingResponse
from starlette.background import BackgroundTask
from sqlalchemy.orm import Session
from app.dependencies import get_db, get_hubcap_game_status
from app.services.manifest_service import download_manifest
from app.services.depot_service import download_manifesthub2_depot

router = APIRouter(prefix="/api",tags=["API"])

@router.get("/status/{app_id}")
async def manifest_status(
    app_id: int,
    db: Session = Depends(get_db),
):

    response = await get_hubcap_game_status(db, app_id)

    if response.status_code == 200:
        return response.json()

    if response.status_code == 404:
        raise HTTPException(
            404,
            "Game not found."
        )

    raise HTTPException(
        response.status_code,
        "Failed to fetch manifest status."
    )

#GET
#/api/manifest/{app_id}?source=hubcap|ManifestHub2
#Download a game manifest ZIP file. Counts toward your daily usage (hubcap only).
@router.get("/manifest/{app_id}")
async def download_manifest_endpoint(
    app_id: int,
    source: Literal["hubcap", "ryuu", "ManifestHub2"] = Query("ManifestHub2"),
    db: Session = Depends(get_db),
):
    try:
        client, response = await download_manifest(db, app_id, source)

    except ValueError:
        raise HTTPException(
            401,
            "Hubcap API key is not configured."
        )

    except httpx.RequestError:
        raise HTTPException(
            502,
            f"Failed to reach {source} manifest source."
        )

    if response.status_code == 404:
        await client.aclose()
        raise HTTPException(
            404,
            f"Manifest not found on {source}."
        )

    if source == "hubcap" and response.status_code in (401, 403):
        await client.aclose()
        raise HTTPException(
            response.status_code,
            "Invalid Hubcap API key."
        )

    if response.status_code != 200:
        status_code = response.status_code
        await client.aclose()

        raise HTTPException(
            status_code,
            f"Failed to download manifest from {source}."
        )

    headers = {}

    for header in (
        "content-type",
        "content-length",
        "content-disposition",
        "content-encoding",
    ):
        if header in response.headers:
            headers[header] = response.headers[header]

        return StreamingResponse(
            response.aiter_raw(),
            status_code=response.status_code,
            headers=headers,
            background=BackgroundTask(client.aclose),
        )

@router.get("/depot/{depot_id}/{manifest_id}")
async def download_depot_endpoint(
    depot_id: int,
    manifest_id: int,
    manifesthub2_depot_apikey: str = Header(...)
):
    try:
        client, response = await download_manifesthub2_depot(manifesthub2_depot_apikey, depot_id, manifest_id)

    except ValueError:
        raise HTTPException(
            401,
            "API key is not configured."
        )

    except httpx.RequestError:
        raise HTTPException(
            502,
            "Failed to reach depot source."
        )

    if response.status_code == 404:
        await client.aclose()
        raise HTTPException(
            404,
            "Manifest not found on server."
        )

    if response.status_code != 200:
        status_code = response.status_code
        await client.aclose()

        raise HTTPException(
            status_code,
            "Failed to download manifest from server."
        )

    headers = {}

    for header in (
        "content-type",
        "content-length",
        "content-disposition",
        "content-encoding",
    ):
        if header in response.headers:
            headers[header] = response.headers[header]

        return StreamingResponse(
            response.aiter_raw(),
            status_code=response.status_code,
            headers=headers,
            background=BackgroundTask(client.aclose),
        )
