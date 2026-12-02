import json
from sqlalchemy.orm import Session

from app.config import DOWNLOAD_DAILY_LIMIT
from app.dependencies import get_setting
from app.models import User

DISCORD_GUILD_ID_KEY = "discord_guild_id"
DISCORD_ROLE_LIMITS_KEY = "discord_role_limits"
DISCORD_DEFAULT_LIMIT_KEY = "discord_default_daily_limit"


def _parse_int(value, default: int) -> int:
    try:
        return int(value)
    except (TypeError, ValueError):
        return default


def get_discord_guild_id(db: Session) -> str | None:
    setting = get_setting(db, DISCORD_GUILD_ID_KEY)

    if setting and setting.value:
        return setting.value.strip() or None

    return None


def get_default_daily_limit(db: Session) -> int:
    setting = get_setting(db, DISCORD_DEFAULT_LIMIT_KEY)

    if setting and setting.value:
        return max(0, _parse_int(setting.value, DOWNLOAD_DAILY_LIMIT))

    return DOWNLOAD_DAILY_LIMIT


def get_discord_role_limits(db: Session) -> list[dict]:
    setting = get_setting(db, DISCORD_ROLE_LIMITS_KEY)

    if not setting or not setting.value:
        return []

    try:
        raw = json.loads(setting.value)
    except (TypeError, ValueError):
        return []

    if not isinstance(raw, list):
        return []

    role_limits: list[dict] = []
    seen: set[str] = set()

    for item in raw:
        if not isinstance(item, dict):
            continue

        role_id = str(item.get("role_id") or "").strip()

        if not role_id or role_id in seen:
            continue

        limit = _parse_int(item.get("daily_limit"), -1)

        if limit < 0:
            continue

        seen.add(role_id)
        role_limits.append(
            {
                "role_id": role_id,
                "role_name": str(item.get("role_name") or "").strip(),
                "daily_limit": limit,
            }
        )

    return role_limits


def get_user_role_ids(user: User) -> list[str]:
    if not user.roles:
        return []

    try:
        raw = json.loads(user.roles)
    except (TypeError, ValueError):
        return []

    if not isinstance(raw, list):
        return []

    role_ids: list[str] = []

    for role_id in raw:
        role_id = str(role_id).strip()

        if role_id and role_id not in role_ids:
            role_ids.append(role_id)

    return role_ids


def daily_limit_for_role_ids(
    role_ids: list[str],
    role_limits: list[dict],
    default_limit: int,
) -> int:
    limits = {
        role_limit["role_id"]: role_limit["daily_limit"]
        for role_limit in role_limits
    }

    matched = [limits[role_id] for role_id in role_ids if role_id in limits]

    if matched:
        # When a member has multiple configured roles, the highest limit wins.
        return max(matched)

    return default_limit


def daily_limit_for_user(db: Session, user: User) -> int:
    return daily_limit_for_role_ids(
        get_user_role_ids(user),
        get_discord_role_limits(db),
        get_default_daily_limit(db),
    )


def get_discord_settings(db: Session) -> dict:
    return {
        "guild_id": get_discord_guild_id(db) or "",
        "default_daily_limit": get_default_daily_limit(db),
        "role_limits": get_discord_role_limits(db),
    }
