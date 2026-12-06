import secrets
import httpx
import logging
from datetime import datetime, timezone
from fastapi import Depends, Header, HTTPException
from sqlalchemy.orm import Session
from sqlalchemy import text
from app.database import SessionLocal, engine
from app.models import AppSetting, User
from app.config import (
    ADMIN_API_KEY,
    ADMIN_USERNAME,
    ADMIN_PASSWORD,
    FORCE_DATABASE_DOWN,
    HUBCAP_API,
)

def get_db():
    db = SessionLocal()
    try:
        yield db
    finally:
        db.close()

def get_bearer_token(authorization: str | None = Header(default=None)) -> str:
    if not authorization or not authorization.lower().startswith("bearer "):
        raise HTTPException(
            status_code=401,
            detail="Login with Discord is required.",
            headers={"WWW-Authenticate": "Bearer"},
        )

    token = authorization.split(" ", 1)[1].strip()

    if not token:
        raise HTTPException(
            status_code=401,
            detail="Login with Discord is required.",
            headers={"WWW-Authenticate": "Bearer"},
        )

    return token

def get_current_user(
    token: str = Depends(get_bearer_token),
    db: Session = Depends(get_db),
) -> User:
    from app.services.auth_service import get_user_by_token

    user = get_user_by_token(db, token)

    if user is None:
        raise HTTPException(
            status_code=401,
            detail="Session is invalid or expired. Please login again.",
            headers={"WWW-Authenticate": "Bearer"},
        )

    return user

def verify_admin_credentials(username: str, password: str) -> bool:
    if ADMIN_USERNAME is not None and ADMIN_PASSWORD is not None:
        username_ok = secrets.compare_digest(username, ADMIN_USERNAME)
        password_ok = secrets.compare_digest(password, ADMIN_PASSWORD)
        return username_ok and password_ok

    # Fallback for deployments that only configure ADMIN_API_KEY:
    # sign in with username "admin" and the admin API key as the password.
    if ADMIN_API_KEY is None:
        return False

    return username == "admin" and secrets.compare_digest(password, ADMIN_API_KEY)

def verify_admin_key(x_api_key: str = Header(...)):
    if ADMIN_API_KEY is None or not secrets.compare_digest(x_api_key, ADMIN_API_KEY):
        raise HTTPException(
            status_code=401,
            detail="Invalid API Key"
        )

def get_setting(db: Session, key: str) -> AppSetting | None:
    return db.query(AppSetting).filter(AppSetting.key == key).first()

def set_setting(db: Session, key: str, value: str) -> AppSetting:
    setting = get_setting(db, key)

    if setting is None:
        setting = AppSetting(key=key, value=value)
        db.add(setting)
    else:
        setting.value = value
        setting.updated_at = datetime.now(timezone.utc)

    db.commit()
    db.refresh(setting)
    return setting

async def get_hubcap_game_status(db: Session, app_id: int):
    from app.services.authorization_service import get_hubcap_api_key

    hubcap_api_key = get_hubcap_api_key(db)

    async with httpx.AsyncClient(timeout=30) as client:
        response = await client.get(
            f"{HUBCAP_API}/status/{app_id}",
            headers={
                "Authorization": f"Bearer {hubcap_api_key}"
            }
        )

        return response

async def get_hubcap_library_stats(db: Session):
    from app.services.authorization_service import get_hubcap_cookie
    hubcap_cookie = get_hubcap_cookie(db)

    async with httpx.AsyncClient(timeout=30) as client:
        response = await client.get(
            "https://hubcapmanifest.com/api/library-stats",
            headers={
                "User-Agent": "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/158.0.0.0 Safari/537.36",
                "Cookie": f"{hubcap_cookie}"
            }
        )

        return response

logger = logging.getLogger(__name__)
def database_is_reachable() -> bool:
    if FORCE_DATABASE_DOWN:
        logger.warning("FORCE_DATABASE_DOWN is enabled; reporting database as unreachable.")
        return False

    try:
        with engine.connect() as connection:
            connection.execute(text("SELECT 1"))
        return True
    except Exception:
        logger.exception("Database health check failed")
        return False