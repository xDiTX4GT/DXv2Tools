import secrets
from app.database import SessionLocal
from app.config import ADMIN_API_KEY, ADMIN_USERNAME, ADMIN_PASSWORD

def get_db():
    db = SessionLocal()
    try:
        yield db
    finally:
        db.close()

def verify_admin_credentials(username: str, password: str) -> bool:
    if ADMIN_USERNAME is None or ADMIN_PASSWORD is None or ADMIN_API_KEY is None:
        return False

    username_ok = secrets.compare_digest(username, ADMIN_USERNAME)
    password_ok = secrets.compare_digest(password, ADMIN_PASSWORD)

    return username_ok and password_ok
