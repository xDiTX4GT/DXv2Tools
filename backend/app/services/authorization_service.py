from sqlalchemy.orm import Session
from app.dependencies import get_setting

def get_hubcap_api_key(db: Session) -> str | None:
    setting = get_setting(db, "hubcap_api_key")
    if setting and setting.value:
        return setting.value

    return None

def get_ryuu2_cookie(db: Session) -> str | None:
    setting = get_setting(db, "ryuu2_cookie")
    if setting and setting.value:
        return setting.value
    
    return None

def get_hubcap_cookie(db: Session) -> str | None:
    setting = get_setting(db, "hubcap_cookie")
    if setting and setting.value:
        return setting.value
    
    return None