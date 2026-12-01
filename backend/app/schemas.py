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