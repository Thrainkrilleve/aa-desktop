from django.urls import path

from .api import get_api

urlpatterns = [
    path("api/desktop/v1/", get_api().urls),
]
