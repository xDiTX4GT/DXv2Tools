from urllib.parse import urlencode
from fastapi import APIRouter, Depends, HTTPException, Query
from fastapi.responses import RedirectResponse
from sqlalchemy.orm import Session
from app.config import FRONTEND_URL
from app.dependencies import get_db, get_bearer_token, get_current_user
from app.models import User
from app.schemas import DiscordUserResponse
from app.services import auth_service
from app.services.setting_service import get_discord_guild_id

router = APIRouter(prefix="/api/auth", tags=["Auth"])


def _frontend_redirect(token: str | None = None, error: str | None = None) -> str:
    base = FRONTEND_URL.rstrip("/")
    params: dict[str, str] = {"auth_callback": "1"}

    if token:
        params["token"] = token

    if error:
        params["error"] = error

    return f"{base}/#{urlencode(params)}"


@router.get("/discord/login")
def discord_login(db: Session = Depends(get_db)):
    if not auth_service.discord_configured():
        raise HTTPException(
            status_code=503,
            detail="Discord OAuth2 is not configured on the server.",
        )

    state = auth_service.create_oauth_state(db)
    return RedirectResponse(auth_service.build_authorize_url(state), status_code=302)


@router.get("/discord/callback")
async def discord_callback(
    code: str | None = Query(default=None),
    state: str | None = Query(default=None),
    error: str | None = Query(default=None),
    db: Session = Depends(get_db),
):
    if error:
        return RedirectResponse(_frontend_redirect(error=error), status_code=302)

    if not code or not state:
        return RedirectResponse(_frontend_redirect(error="missing_code"), status_code=302)

    if not auth_service.consume_oauth_state(db, state):
        return RedirectResponse(_frontend_redirect(error="invalid_state"), status_code=302)

    try:
        discord_user, access_token = await auth_service.exchange_code_for_user(code)
        guild_id = get_discord_guild_id(db)
        role_ids: list[str] = []
        in_guild = False

        if guild_id:
            member = await auth_service.fetch_guild_member(access_token, guild_id)

            if member is not None:
                role_ids = [str(role_id) for role_id in member.get("roles", [])]
                in_guild = True

        user = auth_service.upsert_user(
            db,
            discord_user,
            role_ids=role_ids,
            in_guild=in_guild,
        )
        token = auth_service.create_user_session(db, user)
    except Exception:
        return RedirectResponse(_frontend_redirect(error="oauth_failed"), status_code=302)

    return RedirectResponse(_frontend_redirect(token=token), status_code=302)


@router.get("/me", response_model=DiscordUserResponse)
def me(
    user: User = Depends(get_current_user),
    db: Session = Depends(get_db),
):
    return auth_service.build_user_response(db, user)


@router.post("/logout")
def logout(
    token: str = Depends(get_bearer_token),
    db: Session = Depends(get_db),
):
    auth_service.delete_session(db, token)
    return {"detail": "Logged out."}
