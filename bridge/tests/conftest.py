from datetime import timedelta

import pytest
from django.contrib.auth import get_user_model
from django.contrib.auth.models import Group, Permission
from django.utils import timezone
from oauth2_provider.models import get_access_token_model, get_application_model


@pytest.fixture
def user(db):
    user_model = get_user_model()
    account = user_model.objects.create_user(
        username="pilot",
        password="not-used-by-the-api",
    )
    group = Group.objects.create(name="Members")
    account.groups.add(group)
    permission = Permission.objects.get(codename="view_group")
    account.user_permissions.add(permission)
    return account


@pytest.fixture
def other_user(db):
    user_model = get_user_model()
    return user_model.objects.create_user(username="other", password="not-used-by-the-api")


@pytest.fixture
def application(db):
    application_model = get_application_model()
    return application_model.objects.create(
        name="AA Desktop",
        client_id="example-desktop-public-client",
        client_type=application_model.CLIENT_PUBLIC,
        authorization_grant_type=application_model.GRANT_AUTHORIZATION_CODE,
        redirect_uris="http://127.0.0.1/callback http://[::1]/callback",
        skip_authorization=False,
    )


def issue_token(user, application, *, scope, expires_in=60, token="example-access-token"):
    access_token_model = get_access_token_model()
    return access_token_model.objects.create(
        user=user,
        application=application,
        token=token,
        expires=timezone.now() + timedelta(seconds=expires_in),
        scope=scope,
    )


@pytest.fixture
def core_token(user, application):
    return issue_token(
        user,
        application,
        scope="openid profile offline_access desktop.core",
        token="example-access-token-core",
    )
