import asyncio
import json
from datetime import datetime, timezone

import httpx
from fastapi import APIRouter, Depends, HTTPException, Request
from sqlalchemy import func
from sqlalchemy.orm import Session

from app.config import ADMIN_API_KEY, RYUU2_USAGE_URL, RYUU2_USAGE_LIMIT
from app.dependencies import (
    database_is_reachable,
    get_db,
    set_setting,
    verify_admin_credentials,
    verify_admin_key,
)
from app.limiter import limiter
from app.models import DownloadRecord, User
from app.schemas import (
    AdminLoginRequest,
    AdminLoginResponse,
    DiscordSettingsUpdate,
    SourceSettingsUpdate,
)
from app.services.auth_service import avatar_url
from app.services.authorization_service import (
    get_hubcap_api_key,
    get_hubcap_cookie,
    get_ryuu2_cookie,
)
from app.services.setting_service import (
    daily_limit_for_role_ids,
    get_default_daily_limit,
    get_discord_role_limits,
    get_discord_settings,
    get_user_role_ids,
)

router = APIRouter(prefix="/api/admin", tags=["Admin"])


def _day_start() -> datetime:
    return datetime.now(timezone.utc).replace(hour=0, minute=0, second=0, microsecond=0)


def _serialize_user(
    user: User,
    downloads_today: int,
    role_limits: list[dict],
    default_limit: int,
    role_name_map: dict[str, str],
) -> dict:
    role_ids = get_user_role_ids(user)
    daily_limit = daily_limit_for_role_ids(role_ids, role_limits, default_limit)

    return {
        "id": user.id,
        "discord_id": user.discord_id,
        "username": user.username,
        "global_name": user.global_name,
        "avatar_url": avatar_url(user),
        "roles": role_ids,
        "role_names": [role_name_map.get(role_id) or role_id for role_id in role_ids],
        "in_guild": bool(user.in_guild),
        "downloads_today": downloads_today,
        "daily_limit": daily_limit,
        "downloads_remaining": max(0, daily_limit - downloads_today),
        "last_login_at": user.last_login_at.isoformat() if user.last_login_at else None,
    }


def _role_settings(db: Session) -> tuple[list[dict], int, dict[str, str]]:
    role_limits = get_discord_role_limits(db)
    default_limit = get_default_daily_limit(db)
    role_name_map = {
        role_limit["role_id"]: role_limit["role_name"]
        for role_limit in role_limits
        if role_limit["role_name"]
    }
    return role_limits, default_limit, role_name_map


@router.post("/login", response_model=AdminLoginResponse)
@limiter.limit("5/minute")
async def login(request: Request, data: AdminLoginRequest):
    if not verify_admin_credentials(data.username, data.password):
        raise HTTPException(
            status_code=401,
            detail="Incorrect username or password.",
        )

    return AdminLoginResponse(api_key=ADMIN_API_KEY, username=data.username)


@router.get("/dashboard")
async def dashboard(
    db: Session = Depends(get_db),
    _: None = Depends(verify_admin_key),
):
    database_ok = await asyncio.to_thread(database_is_reachable)
    day_start = _day_start()
    downloads_today_query = db.query(DownloadRecord).filter(
        DownloadRecord.created_at >= day_start
    )

    return {
        "total_users": db.query(User).count(),
        "downloads_today": downloads_today_query.count(),
        "unique_games_today": (
            downloads_today_query.with_entities(
                func.count(func.distinct(DownloadRecord.app_id))
            ).scalar()
            or 0
        ),
        "total_downloads": db.query(DownloadRecord).count(),
        "health": {
            "status": "ok" if database_ok else "error",
            "backend": "ok",
            "database": "ok" if database_ok else "error",
        },
        "generated_at": datetime.now(timezone.utc).isoformat(),
    }


@router.get("/users")
async def list_users(
    db: Session = Depends(get_db),
    _: None = Depends(verify_admin_key),
):
    role_limits, default_limit, role_name_map = _role_settings(db)
    day_start = _day_start()

    counts = dict(
        db.query(DownloadRecord.user_id, func.count(DownloadRecord.id))
        .filter(DownloadRecord.created_at >= day_start)
        .group_by(DownloadRecord.user_id)
        .all()
    )

    users = db.query(User).order_by(User.last_login_at.desc()).all()

    return [
        _serialize_user(
            user,
            int(counts.get(user.id, 0)),
            role_limits,
            default_limit,
            role_name_map,
        )
        for user in users
    ]


@router.post("/users/{user_id}/reset-downloads")
async def reset_user_downloads(
    user_id: int,
    db: Session = Depends(get_db),
    _: None = Depends(verify_admin_key),
):
    user = db.query(User).filter(User.id == user_id).first()

    if user is None:
        raise HTTPException(status_code=404, detail="User not found.")

    deleted = (
        db.query(DownloadRecord)
        .filter(
            DownloadRecord.user_id == user_id,
            DownloadRecord.created_at >= _day_start(),
        )
        .delete(synchronize_session=False)
    )
    db.commit()

    role_limits, default_limit, role_name_map = _role_settings(db)

    return {
        "reset": deleted,
        "user": _serialize_user(
            user,
            0,
            role_limits,
            default_limit,
            role_name_map,
        ),
    }


@router.get("/settings/source")
async def get_source_settings(
    db: Session = Depends(get_db),
    _: None = Depends(verify_admin_key),
):
    return {
        "hubcap_api_key": get_hubcap_api_key(db) or "",
        "hubcap_cookie": get_hubcap_cookie(db) or "",
        "ryuu_cookie": get_ryuu2_cookie(db) or "",
    }


@router.put("/settings/source")
async def update_source_settings(
    data: SourceSettingsUpdate,
    db: Session = Depends(get_db),
    _: None = Depends(verify_admin_key),
):
    if data.hubcap_api_key is not None:
        set_setting(db, "hubcap_api_key", data.hubcap_api_key.strip())

    if data.hubcap_cookie is not None:
        set_setting(db, "hubcap_cookie", data.hubcap_cookie.strip())

    if data.ryuu_cookie is not None:
        set_setting(db, "ryuu2_cookie", data.ryuu_cookie.strip())

    return {
        "hubcap_api_key": get_hubcap_api_key(db) or "",
        "hubcap_cookie": get_hubcap_cookie(db) or "",
        "ryuu_cookie": get_ryuu2_cookie(db) or "",
    }


@router.get("/settings/discord")
async def read_discord_settings(
    db: Session = Depends(get_db),
    _: None = Depends(verify_admin_key),
):
    return get_discord_settings(db)


@router.put("/settings/discord")
async def update_discord_settings(
    data: DiscordSettingsUpdate,
    db: Session = Depends(get_db),
    _: None = Depends(verify_admin_key),
):
    role_limits: list[dict] = []
    seen: set[str] = set()

    for role in data.role_limits:
        role_id = role.role_id.strip()

        if not role_id or role_id in seen:
            continue

        seen.add(role_id)
        role_limits.append(
            {
                "role_id": role_id,
                "role_name": (role.role_name or "").strip(),
                "daily_limit": role.daily_limit,
            }
        )

    set_setting(db, "discord_guild_id", (data.guild_id or "").strip())
    set_setting(db, "discord_default_daily_limit", str(data.default_daily_limit))
    set_setting(db, "discord_role_limits", json.dumps(role_limits))

    return get_discord_settings(db)


@router.get("/hubcap/usage")
async def proxy_user_stats(
    db: Session = Depends(get_db),
    _: None = Depends(verify_admin_key),
):
    hubcap_api_key = get_hubcap_api_key(db)

    if not hubcap_api_key:
        raise HTTPException(
            status_code=400,
            detail="Hubcap API key is not configured.",
        )

    headers = {"Authorization": f"Bearer {hubcap_api_key}"}

    try:
        async with httpx.AsyncClient(timeout=30.0) as client:
            response = await client.get(
                "https://hubcapmanifest.com/api/v1/user/stats",
                headers=headers,
            )

        response.raise_for_status()
        return response.json()

    except httpx.HTTPStatusError as e:
        if e.response.status_code in (401, 403):
            raise HTTPException(
                status_code=502,
                detail="The Hubcap API key is invalid or has expired. Update the API key in the Settings page.",
            )

        raise HTTPException(
            status_code=e.response.status_code,
            detail=e.response.json() if e.response.content else e.response.text,
        )

    except httpx.RequestError as e:
        raise HTTPException(
            status_code=502,
            detail=f"Failed to connect to upstream API: {str(e)}",
        )


@router.get("/ryuu/usage")
async def get_ryuu2_usage(
    _: None = Depends(verify_admin_key),
):
    try:
        async with httpx.AsyncClient(timeout=30.0) as client:
            response = await client.get(RYUU2_USAGE_URL)

        response.raise_for_status()
        data = response.json()
    except httpx.HTTPStatusError:
        raise HTTPException(
            status_code=502,
            detail="Failed to fetch Ryuu2 usage.",
        )
    except (httpx.RequestError, ValueError):
        raise HTTPException(
            status_code=502,
            detail="Failed to fetch Ryuu2 usage.",
        )

    count = int(data.get("count") or 0)
    reset_in_seconds = int(data.get("reset_in_seconds") or 0)

    return {
        "count": count,
        "limit": RYUU2_USAGE_LIMIT,
        "remaining": max(RYUU2_USAGE_LIMIT - count, 0),
        "reset_in_seconds": reset_in_seconds,
    }
