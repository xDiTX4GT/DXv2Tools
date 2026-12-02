from fastapi import FastAPI, Request
from fastapi.middleware.cors import CORSMiddleware
from fastapi.responses import FileResponse, JSONResponse
from slowapi.errors import RateLimitExceeded
from sqlalchemy import inspect, text
from app.config import BASE_DIR, ALLOWED_ORIGINS
from app.database import engine
from app.limiter import limiter
from app import models
from app.routers.admin_router import router as admin_router
from app.routers.api_router import router as api_router
from app.routers.auth_router import router as auth_router

models.Base.metadata.create_all(bind=engine)


def ensure_user_columns() -> None:
    """Add columns introduced after the first deployment without a migration tool."""
    inspector = inspect(engine)

    if "users" not in inspector.get_table_names():
        return

    columns = {column["name"] for column in inspector.get_columns("users")}
    statements: list[str] = []
    is_postgres = engine.dialect.name == "postgresql"
    add_column = "ADD COLUMN IF NOT EXISTS" if is_postgres else "ADD COLUMN"

    if "roles" not in columns:
        statements.append(f"ALTER TABLE users {add_column} roles TEXT")

    if "in_guild" not in columns:
        default_value = "FALSE" if is_postgres else "0"
        statements.append(
            f"ALTER TABLE users {add_column} in_guild "
            f"BOOLEAN NOT NULL DEFAULT {default_value}"
        )

    if not statements:
        return

    with engine.begin() as connection:
        for statement in statements:
            connection.execute(text(statement))


ensure_user_columns()

app= FastAPI ()

app.state.limiter = limiter
@app.exception_handler(RateLimitExceeded)
async def rate_limit_handler(request: Request, exc: RateLimitExceeded):
    return JSONResponse(
        status_code=429,
        content={"detail": f"Too many requests, please try again later. ({exc.detail})"},
    )

app.add_middleware(
    CORSMiddleware,
    allow_origins=ALLOWED_ORIGINS or ["*"],
    allow_credentials=bool(ALLOWED_ORIGINS),
    allow_methods=["*"],
    allow_headers=["*"],
)

@app.get("/")
def root():
    return {"info": "OK"}

@app.get("/favicon.ico")
def favicon():
    return FileResponse(f"{BASE_DIR}/static/favicon.ico")

app.include_router(admin_router)

app.include_router(auth_router)

app.include_router(api_router)
