from pydantic import BaseModel, Field

class AdminLoginRequest(BaseModel):
    username: str = Field(..., min_length=1)
    password: str = Field(..., min_length=1)

class AdminLoginResponse(BaseModel):
    api_key: str
    username: str

class DiscordUserResponse(BaseModel):
    discord_id: str
    username: str
    global_name: str | None = None
    avatar_url: str | None = None
    downloads_today: int
    daily_limit: int
    downloads_remaining: int

class SourceSettingsUpdate(BaseModel):
    hubcap_api_key: str | None = None
    hubcap_cookie: str | None = None
    ryuu_cookie: str | None = None

class DiscordRoleLimit(BaseModel):
    role_id: str = Field(..., min_length=1)
    role_name: str | None = None
    daily_limit: int = Field(..., ge=0)

class DiscordSettingsUpdate(BaseModel):
    guild_id: str | None = None
    default_daily_limit: int = Field(..., ge=0)
    role_limits: list[DiscordRoleLimit] = Field(default_factory=list)
