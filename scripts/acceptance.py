"""The release runner and evidence checker must agree on the required tests."""

DISTRO_TESTS = (
    'startup.py', 'browsing.py', 'security_browser.py', 'terminals.py', 'limits.py',
    'resources.py', 'script_http.py', 'modules.py', 'css_import.py', 'player.py', 'navigation.py', 'resize_input.py',
    'notices.py', 'capacity.py', 'events.py', 'modern_web.py', 'borders.py', 'experience.py', 'ux.py',
    'history.py', 'cookies.py', 'downloads.py', 'images.py', 'graphics.py', 'videos.py',
    'suggestions.py', 'unicode_input.py',
)
RELEASE_TESTS = DISTRO_TESTS + ('guarded_dns.py', 'fuzz_worker.py', 'memory.py', 'github_smoke.py')
