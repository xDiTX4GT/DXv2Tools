import asyncio
import httpx
from datetime import datetime, timezone
from typing import Literal
from fastapi import APIRouter, Header, Depends, HTTPException, Query, Request
from fastapi.responses import JSONResponse, StreamingResponse
from starlette.background import BackgroundTask
from sqlalchemy.orm import Session
from app.limiter import limiter
from app.dependencies import get_db, get_hubcap_game_status, get_current_user, database_is_reachable, logger, get_hubcap_library_stats
from app.models import User
from app.services.auth_service import (
    quota_exceeded,
    record_download_in_new_session,
    downloads_remaining,
)
from app.services.manifest_service import download_manifest
from app.services.depot_service import download_manifesthub2_depot
from app.services.setting_service import daily_limit_for_user, get_discord_guild_id

router = APIRouter(prefix="/api",tags=["API"])

@router.get("/health")
async def health_check():
    database_ok = await asyncio.to_thread(database_is_reachable)

    payload = {
        "status": "ok" if database_ok else "error",
        "checks": {
            "backend": "ok",
            "database": "ok" if database_ok else "error",
        },
        "timestamp": datetime.now(timezone.utc).isoformat(),
    }

    if not database_ok:
        return JSONResponse(status_code=503, content=payload)

    return payload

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
#Download a game manifest ZIP file. Requires Discord login and counts toward the daily limit.
@router.get("/manifest/{app_id}")
async def download_manifest_endpoint(
    app_id: int,
    source: Literal["hubcap", "ryuu", "ManifestHub2"] = Query("ManifestHub2"),
    user: User = Depends(get_current_user),
    db: Session = Depends(get_db),
):
    if get_discord_guild_id(db) and not user.in_guild:
        raise HTTPException(
            status_code=403,
            detail=(
                "You must be a member of the Discord server to download manifests. "
                "Please join the server and login again."
            ),
        )

    daily_limit = daily_limit_for_user(db, user)

    if quota_exceeded(db, user):
        raise HTTPException(
            status_code=429,
            detail=(
                f"Daily download limit reached ({daily_limit}/day). "
                "Please try again tomorrow."
            ),
        )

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

    remaining_before = downloads_remaining(db, user)

    headers = {
        "x-downloads-remaining": str(max(0, remaining_before - 1)),
        "x-downloads-limit": str(daily_limit),
    }

    for header in (
        "content-type",
        "content-length",
        "content-disposition",
        "content-encoding",
    ):
        if header in response.headers:
            headers[header] = response.headers[header]

    async def stream_body():
        try:
            async for chunk in response.aiter_raw():
                yield chunk
        except (asyncio.CancelledError, httpx.HTTPError, OSError):
            raise
        else:
            try:
                await asyncio.to_thread(
                    record_download_in_new_session,
                    user.id,
                    app_id,
                    source,
                )
            except Exception:
                logger.exception("Failed to record download for user %s", user.id)
        finally:
            try:
                await response.aclose()
            except Exception:
                pass
            try:
                await client.aclose()
            except Exception:
                pass

    body_iterator = stream_body()

    async def cleanup():
        try:
            await body_iterator.aclose()
        except Exception:
            pass
        try:
            await client.aclose()
        except Exception:
            pass

    return StreamingResponse(
        body_iterator,
        status_code=response.status_code,
        headers=headers,
        background=BackgroundTask(cleanup),
    )

@router.get("/depot/{depot_id}/{manifest_id}")
@limiter.limit("5/minute")
async def download_depot_endpoint(
    request: Request,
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

@router.get("/library-stats")
async def library_stats(
    db: Session = Depends(get_db),
):

    response = await get_hubcap_library_stats(db)

    if response.status_code == 200:
        return response.json()

    if response.status_code == 404:
        raise HTTPException(
            404,
            "Library not found."
        )

    raise HTTPException(
        response.status_code,
        "Failed to fetch library stats."
    )