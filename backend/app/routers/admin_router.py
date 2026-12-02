import httpx
from fastapi import APIRouter, HTTPException, Request, Depends
from sqlalchemy.orm import Session
from app.limiter import limiter
from app.schemas import AdminLoginRequest, AdminLoginResponse
from app.dependencies import get_db, verify_admin_credentials, verify_admin_key
from app.config import ADMIN_API_KEY, RYUU2_USAGE_URL, RYUU2_USAGE_LIMIT
from app.services.authorization_service import get_hubcap_api_key

router = APIRouter(prefix="/api/admin",tags=["Admin"])

@router.post("/login", response_model=AdminLoginResponse)
@limiter.limit("5/minute")
async def login(request: Request, data: AdminLoginRequest):
    if not verify_admin_credentials(data.username, data.password):
        raise HTTPException(
            status_code=401,
            detail="Incorrect username or password."
        )

    return AdminLoginResponse(api_key=ADMIN_API_KEY, username=data.username)

@router.get("/hubcap/usage")
async def proxy_user_stats(
    db: Session = Depends(get_db),
    _: None = Depends(verify_admin_key),
):
    hubcap_api_key = get_hubcap_api_key(db)
    headers = {
        "Authorization": f"Bearer {hubcap_api_key}"
    }

    try:
        async with httpx.AsyncClient(timeout=30.0) as client:
            response = await client.get("https://hubcapmanifest.com/api/v1/user/stats",
                headers=headers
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