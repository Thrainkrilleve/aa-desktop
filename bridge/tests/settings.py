"""Settings for the bridge's own tests.

This is not an Alliance Auth installation. The tests exercise token checks,
scopes, and the launcher against Django and django-oauth-toolkit directly.
"""

SECRET_KEY = "test-only-not-a-secret"

DEBUG = False

ALLOWED_HOSTS = ["testserver", "localhost"]

INSTALLED_APPS = [
    "django.contrib.auth",
    "django.contrib.contenttypes",
    "django.contrib.sessions",
    "oauth2_provider",
    "aa_desktop_bridge",
]

MIDDLEWARE = [
    "django.contrib.sessions.middleware.SessionMiddleware",
    "django.contrib.auth.middleware.AuthenticationMiddleware",
]

ROOT_URLCONF = "tests.urls"

DATABASES = {
    "default": {
        "ENGINE": "django.db.backends.sqlite3",
        "NAME": ":memory:",
    }
}

CACHES = {
    "default": {
        "BACKEND": "django.core.cache.backends.locmem.LocMemCache",
    }
}

USE_TZ = True

DEFAULT_AUTO_FIELD = "django.db.models.BigAutoField"

AUTH_PASSWORD_VALIDATORS = []

OAUTH2_PROVIDER = {
    "PKCE_REQUIRED": True,
    "SCOPES": {
        "openid": "OpenID Connect",
        "profile": "Profile",
        "offline_access": "Refresh token",
        "desktop.core": "AA Desktop core",
        "desktop.notifications": "Notifications",
        # desktop.example.write is left out on purpose: desktop_modules reports it.
        "desktop.example.read": "Example items",
        "desktop.board.read": "See the board",
        "desktop.board.write": "Upload to the board",
    },
}

AA_DESKTOP_OIDC_CLIENT_ID = "example-desktop-public-client"
