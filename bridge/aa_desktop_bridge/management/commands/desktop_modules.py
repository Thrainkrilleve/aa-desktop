"""``manage.py desktop_modules``: which desktop modules are mounted, and why not.

Exits 1 when a module was skipped or a module scope is not registered in
``OAUTH2_PROVIDER["SCOPES"]``, so an image build can stop on it.
"""

from __future__ import annotations

from django.core.management.base import BaseCommand, CommandError
from oauth2_provider.scopes import get_scopes_backend

from aa_desktop_bridge.api import get_registry


class Command(BaseCommand):
    help = "List AA Desktop modules from desktop_module_hook: mounted, skipped, and unregistered scopes."

    def handle(self, *args, **options):
        registry = get_registry()
        registered = set(get_scopes_backend().get_all_scopes())
        problems = 0

        if not registry.mounted and not registry.skipped:
            self.stdout.write("No desktop modules are registered.")

        for module in registry.mounted:
            if module.required_permissions:
                requires = ", ".join(module.required_permissions)
            else:
                requires = "any signed-in user"
            self.stdout.write(
                f"mounted  {module.id} {module.version} at modules/{module.id}/ "
                f"(requires {requires})"
            )
            for scope in sorted(module.scopes):
                if scope in registered:
                    self.stdout.write(f"         scope {scope}")
                else:
                    problems += 1
                    self.stdout.write(
                        f"         scope {scope}: not in OAUTH2_PROVIDER['SCOPES'], "
                        "so it cannot be granted"
                    )

        for skipped in registry.skipped:
            problems += 1
            self.stdout.write(f"skipped  {skipped.source}: {skipped.reason}")

        if problems:
            raise CommandError(f"{problems} problem(s) with desktop modules")
