import json
import secrets
import httpx
from datetime import datetime, timedelta, timezone
from urllib.parse import urlencode
from sqlalchemy.orm import Session
from app.config import (
    DISCORD_CLIENT_ID,
    DISCORD_CLIENT_SECRET,
    DISCORD_REDIRECT_URI,
    DISCORD_AUTHORIZE_URL,
    DISCORD_TOKEN_URL,
    DISCORD_USER_URL,
    DISCORD_MEMBER_URL,
    SESSION_TTL_DAYS,
)
from app.models import User, UserSession, DownloadRecord, OAuthState
from app.services.setting_service import daily_limit_for_user

OAUTH_STATE_TTL_MINUTES = 10


def _now() -> datetime:
    return datetime.now(timezone.utc)


def discord_configured() -> bool:
    return bool(DISCORD_CLIENT_ID and DISCORD_CLIENT_SECRET and DISCORD_REDIRECT_URI)


def build_authorize_url(state: str) -> str:
    params = {
        "client_id": DISCORD_CLIENT_ID,
        "redirect_uri": DISCORD_REDIRECT_URI,
        "response_type": "code",
        "scope": "identify guilds.members.read",
        "state": state,
    }
    return f"{DISCORD_AUTHORIZE_URL}?{urlencode(params)}"


def create_oauth_state(db: Session) -> str:
    state = secrets.token_urlsafe(32)
    db.add(
        OAuthState(
            state=state,
            expires_at=_now() + timedelta(minutes=OAUTH_STATE_TTL_MINUTES),
        )
    )
    db.commit()
    return state


def consume_oauth_state(db: Session, state: str) -> bool:
    record = db.query(OAuthState).filter(OAuthState.state == state).first()

    if record is None:
        return False

    db.delete(record)
    db.commit()

    return record.expires_at >= _now()


async def exchange_code_for_user(code: str) -> tuple[dict, str]:
    data = {
        "client_id": DISCORD_CLIENT_ID,
        "client_secret": DISCORD_CLIENT_SECRET,
        "grant_type": "authorization_code",
        "code": code,
        "redirect_uri": DISCORD_REDIRECT_URI,
    }

    async with httpx.AsyncClient(timeout=30) as client:
        token_response = await client.post(
            DISCORD_TOKEN_URL,
            data=data,
            headers={"Content-Type": "application/x-www-form-urlencoded"},
        )

        if token_response.status_code != 200:
            raise ValueError("Failed to exchange Discord authorization code.")

        access_token = token_response.json().get("access_token")

        if not access_token:
            raise ValueError("Discord did not return an access token.")

        user_response = await client.get(
            DISCORD_USER_URL,
            headers={"Authorization": f"Bearer {access_token}"},
        )

        if user_response.status_code != 200:
            raise ValueError("Failed to fetch Discord user profile.")

        return user_response.json(), access_token


async def fetch_guild_member(access_token: str, guild_id: str) -> dict | None:
    async with httpx.AsyncClient(timeout=30) as client:
        response = await client.get(
            DISCORD_MEMBER_URL.format(guild_id=guild_id),
            headers={"Authorization": f"Bearer {access_token}"},
        )

    if response.status_code == 404:
        return None

    if response.status_code != 200:
        raise ValueError("Failed to fetch Discord guild membership.")

    return response.json()


def upsert_user(
    db: Session,
    discord_user: dict,
    role_ids: list[str] | None = None,
    in_guild: bool = True,
) -> User:
    discord_id = str(discord_user.get("id", ""))

    if not discord_id:
        raise ValueError("Discord user profile is missing an id.")

    user = db.query(User).filter(User.discord_id == discord_id).first()

    if user is None:
        user = User(discord_id=discord_id)
        db.add(user)

    user.username = discord_user.get("username") or "unknown"
    user.global_name = discord_user.get("global_name")
    user.email = discord_user.get("email")
    user.avatar = discord_user.get("avatar")
    user.roles = json.dumps(
        sorted(
            {
                str(role_id).strip()
                for role_id in (role_ids or [])
                if str(role_id).strip()
            }
        )
    )
    user.in_guild = in_guild
    user.last_login_at = _now()

    db.commit()
    db.refresh(user)
    return user


def create_user_session(db: Session, user: User) -> str:
    token = secrets.token_urlsafe(48)

    db.add(
        UserSession(
            token=token,
            user_id=user.id,
            expires_at=_now() + timedelta(days=SESSION_TTL_DAYS),
        )
    )
    db.commit()
    return token


def get_user_by_token(db: Session, token: str) -> User | None:
    session = db.query(UserSession).filter(UserSession.token == token).first()

    if session is None:
        return None

    if session.expires_at < _now():
        db.delete(session)
        db.commit()
        return None

    return session.user


def delete_session(db: Session, token: str) -> None:
    session = db.query(UserSession).filter(UserSession.token == token).first()

    if session is not None:
        db.delete(session)
        db.commit()


def _day_start() -> datetime:
    return _now().replace(hour=0, minute=0, second=0, microsecond=0)


def downloads_today(db: Session, user_id: int) -> int:
    return (
        db.query(DownloadRecord)
        .filter(
            DownloadRecord.user_id == user_id,
            DownloadRecord.created_at >= _day_start(),
        )
        .count()
    )


def downloads_remaining(db: Session, user: User) -> int:
    return max(0, daily_limit_for_user(db, user) - downloads_today(db, user.id))


def quota_exceeded(db: Session, user: User) -> bool:
    return downloads_today(db, user.id) >= daily_limit_for_user(db, user)


def record_download(db: Session, user_id: int, app_id: int, source: str) -> None:
    db.add(
        DownloadRecord(
            user_id=user_id,
            app_id=app_id,
            source=source,
        )
    )
    db.commit()


def record_download_in_new_session(user_id: int, app_id: int, source: str) -> None:
    from app.database import SessionLocal

    db = SessionLocal()
    try:
        record_download(db, user_id, app_id, source)
    finally:
        db.close()


def avatar_url(user: User) -> str | None:
    if user.avatar:
        return f"https://cdn.discordapp.com/avatars/{user.discord_id}/{user.avatar}.png?size=128"

    try:
        default_index = (int(user.discord_id) >> 22) % 6
    except (TypeError, ValueError):
        default_index = 0

    return f"https://cdn.discordapp.com/embed/avatars/{default_index}.png"


def build_user_response(db: Session, user: User) -> dict:
    used = downloads_today(db, user.id)
    daily_limit = daily_limit_for_user(db, user)

    return {
        "discord_id": user.discord_id,
        "username": user.username,
        "global_name": user.global_name,
        "avatar_url": avatar_url(user),
        "downloads_today": used,
        "daily_limit": daily_limit,
        "downloads_remaining": max(0, daily_limit - used),
    }
