from django.urls import path

from .api import api

urlpatterns = [
    path("api/desktop/v1/", api.urls),
]
