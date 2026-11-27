from django.http import HttpResponse
from django.urls import include, path


def _empty(_request):
    return HttpResponse(status=204)


timer_patterns = [
    path("", _empty, name="list"),
]

secret_patterns = [
    path("", _empty, name="home"),
]

urlpatterns = [
    path("", include("aa_desktop_bridge.urls")),
    path("timers/", include((timer_patterns, "timers"))),
    path("secret/", include((secret_patterns, "secret"))),
]
