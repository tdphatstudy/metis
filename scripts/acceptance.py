"""The release runner and evidence checker must agree on the required tests."""

DISTRO_TESTS = (
    'startup.py', 'browsing.py', 'security_browser.py', 'terminals.py', 'limits.py',
    'resources.py', 'script_http.py', 'fetch_modes.py', 'modules.py', 'css_import.py', 'player.py', 'navigation.py', 'resize_input.py',
    'notices.py', 'capacity.py', 'events.py', 'modern_web.py', 'borders.py', 'experience.py', 'ux.py',
    'history.py', 'cookies.py', 'downloads.py', 'images.py', 'graphics.py', 'videos.py',
    'suggestions.py', 'unicode_input.py', 'pictures.py', 'continuity.py', 'recovery.py',
    'sso.py', 'websocket.py', 'indexeddb.py', 'uploads.py',
)
RELEASE_TESTS = DISTRO_TESTS + ('session.py', 'guarded_dns.py', 'fuzz_worker.py', 'memory.py', 'github_smoke.py')
