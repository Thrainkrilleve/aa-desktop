"""OAuth scopes the bridge understands.

Register these descriptions on the Alliance Auth instance
(``OAUTH2_PROVIDER['SCOPES']``). The desktop client requests the union of
scopes for features the user has turned on. This phase only requests
``desktop.core``. Later phases add the names below; they are not granted
by any route here.
"""

DESKTOP_CORE = "desktop.core"

# Reserved for later phases. No route accepts these yet.
RESERVED_SCOPES = (
    "desktop.notifications",
    "desktop.groups.read",
    "desktop.groups.write",
    "desktop.services.read",
    "desktop.timers.read",
    "desktop.timers.write",
    "desktop.fleet.read",
    "desktop.fleet.write",
    "desktop.buyback.read",
    "desktop.buyback.quote",
    "desktop.wormhole",
    "desktop.generic.read",
)

SCOPE_DESCRIPTIONS = {
    DESKTOP_CORE: "See your Alliance Auth account and open apps you can already access.",
    "desktop.notifications": "Read and acknowledge Alliance Auth notifications.",
    "desktop.groups.read": "See groups and your membership.",
    "desktop.groups.write": "Request to join or leave groups.",
    "desktop.services.read": "See service link status.",
    "desktop.timers.read": "See upcoming timers.",
    "desktop.timers.write": "Create or edit timers you are allowed to change.",
    "desktop.fleet.read": "See fleets you can see on the site.",
    "desktop.fleet.write": "Record fleet participation.",
    "desktop.buyback.read": "See buyback programs and your contracts.",
    "desktop.buyback.quote": "Price an item list.",
    "desktop.wormhole": "Use the wormhole map service advertised by this server.",
    "desktop.generic.read": "Read admin-approved declarative app data.",
}

# Requested by the desktop client during phase-1 login.
PHASE1_LOGIN_SCOPES = ("openid", "profile", "offline_access", DESKTOP_CORE)
