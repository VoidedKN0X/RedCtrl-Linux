#!/usr/bin/env python3
"""A local stand-in for Reddit's OAuth API, for testing the app without any Reddit account.

  python3 -I tests/mock/mock_reddit.py [port] [data dir]

Everything is synthetic (made-up communities, people and posts). Binds to 127.0.0.1 only.
Run the app against it with REDCTRL_TEST=1 REDCTRL_API=http://127.0.0.1:<port>.

- Tokens: client id "testclient1234"; application-only, authorization code ("goodcode", given
  by /api/v1/authorize.compact's redirect) and refresh grants; tokens live TOKEN_SECONDS.
- Rate-limit headers on every API answer (100 per window).
- Write calls (vote, save, comment, submit, …) are recorded: GET /_log shows them.
- Pictures and an HLS video are served from the data dir (tests/mock/make_media.sh makes them).
"""
import json, os, sys, time, re, urllib.parse
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

PORT = int(sys.argv[1]) if len(sys.argv) > 1 else 18765
DATA = sys.argv[2] if len(sys.argv) > 2 else os.path.join(os.path.dirname(os.path.abspath(__file__)), 'media')
BASE = f'http://127.0.0.1:{PORT}'
CLIENT = 'testclient1234'
TOKEN_SECONDS = int(os.environ.get('MOCK_TOKEN_SECONDS', '3600'))
NOW = int(time.time())

tokens = {}          # token -> (kind, expires)
refresh_tokens = {'refresh-1'}
log = []
state = {'n': 0, 'used': 0, 'reset_at': time.time() + 600}
issued_codes = {'goodcode'}


def img(name, w=1200, h=800):
    u = f'{BASE}/img/{name}'
    return {'source': {'url': u, 'width': w, 'height': h},
            'resolutions': [{'url': u, 'width': 320, 'height': int(320 * h / w)}, {'url': u, 'width': 640, 'height': int(640 * h / w)}]}


SUBS = {
    'gtkdev': dict(title='GTK developers', public_description='Building apps with GTK and libadwaita.', subscribers=48210, active_user_count=312, icon='sub-gtk.png', banner='banner.png', nsfw=False),
    'pinephones': dict(title='Linux phones', public_description='postmarketOS, Phosh, Plasma Mobile and friends.', subscribers=91234, active_user_count=877, icon='sub-phone.png', banner='banner.png', nsfw=False),
    'mountainpics': dict(title='Mountain pictures', public_description='Peaks, ridges and valleys.', subscribers=1203344, active_user_count=4410, icon='sub-mtn.png', banner='banner.png', nsfw=False),
    'spicyart': dict(title='Spicy art', public_description='Art marked 18+.', subscribers=5000, active_user_count=10, icon='sub-mtn.png', banner='', nsfw=True),
}

MD_HTML = ('<!-- SC_OFF --><div class="md"><p>This post has <strong>bold</strong>, <em>italics</em>, <del>strike</del>, '
           '<code>inline code</code>, a <a href="https://example.org/docs">link</a>, a link to <a href="/r/gtkdev">r/gtkdev</a> and a '
           '<span class="md-spoiler-text">hidden spoiler</span>.</p>\n<h2>A heading</h2>\n<blockquote><p>A quote from someone.</p></blockquote>\n'
           '<ul>\n<li>First point</li>\n<li>Second point\n<ol>\n<li>nested one</li>\n</ol></li>\n</ul>\n'
           '<pre><code>fn main() {\n    println!(&quot;hello&quot;);\n}\n</code></pre>\n'
           '<table><thead>\n<tr>\n<th>Phone</th>\n<th align="right">RAM</th>\n</tr>\n</thead><tbody>\n<tr>\n<td>Model A</td>\n<td align="right">8 GB</td>\n</tr>\n<tr>\n<td>Model B</td>\n<td align="right">12 GB</td>\n</tr>\n</tbody></table>\n<hr/>\n<p>The end.</p>\n</div><!-- SC_ON -->')


def post(i, sub, kind, title, **kw):
    s = SUBS[sub]
    d = {
        'id': f'p{i}', 'name': f't3_p{i}', 'title': title, 'subreddit': sub, 'subreddit_name_prefixed': f'r/{sub}',
        'author': kw.get('author', 'alex_test' if i == 1 else f'writer{i}'), 'created_utc': NOW - i * 3700, 'score': 1000 - i * 37,
        'upvote_ratio': 0.93, 'num_comments': 6 + i, 'likes': None, 'saved': False, 'hidden': False, 'over_18': s['nsfw'] or kw.get('nsfw', False),
        'spoiler': kw.get('spoiler', False), 'stickied': i == 0, 'locked': False, 'archived': False, 'permalink': f'/r/{sub}/comments/p{i}/post_{i}/',
        'domain': f'self.{sub}', 'is_self': kind == 'self', 'link_flair_text': kw.get('flair', ''), 'author_flair_text': '', 'edited': False,
        'sr_detail': {'community_icon': f'{BASE}/img/{s["icon"]}', 'display_name': sub},
        'url': f'https://www.reddit.com/r/{sub}/comments/p{i}/post_{i}/', 'selftext': '', 'selftext_html': None, 'thumbnail': 'self',
    }
    if kind == 'self':
        d['selftext'] = kw.get('text', 'Plain text body.')
        d['selftext_html'] = kw.get('html', f'<!-- SC_OFF --><div class="md"><p>{kw.get("text", "Plain text body.")}</p></div><!-- SC_ON -->')
    elif kind == 'image':
        d.update(post_hint='image', domain='i.redd.it', url=f'{BASE}/img/{kw["img"]}', thumbnail=f'{BASE}/img/{kw["img"]}', preview={'images': [img(kw['img'], *kw.get('size', (1200, 800)))], 'enabled': True})
    elif kind == 'gallery':
        ids = kw['imgs']
        d.update(is_gallery=True, domain='reddit.com', url=f'https://www.reddit.com/gallery/p{i}', thumbnail=f'{BASE}/img/{ids[0]}',
                 gallery_data={'items': [{'media_id': f'm{k}', 'id': k, 'caption': f'Picture {k + 1}' if k == 0 else ''} for k in range(len(ids))]},
                 media_metadata={f'm{k}': {'status': 'valid', 'e': 'Image', 'm': 'image/png', 's': {'u': f'{BASE}/img/{n}', 'x': 1200, 'y': 900}, 'p': [{'u': f'{BASE}/img/{n}', 'x': 640, 'y': 480}]} for k, n in enumerate(ids)})
    elif kind == 'video':
        d.update(post_hint='hosted:video', is_video=True, domain='v.redd.it', url=f'{BASE}/hls/master.m3u8', thumbnail=f'{BASE}/img/poster.png',
                 preview={'images': [img('poster.png', 1280, 720)]},
                 secure_media={'reddit_video': {'hls_url': f'{BASE}/hls/master.m3u8', 'dash_url': '', 'fallback_url': f'{BASE}/hls/master.m3u8', 'width': 1280, 'height': 720, 'duration': 10, 'is_gif': False}})
    elif kind == 'link':
        d.update(post_hint='link', domain='example.org', url='https://example.org/article', thumbnail=f'{BASE}/img/link.png', preview={'images': [img('link.png', 1200, 630)]})
    elif kind == 'poll':
        d['selftext'] = 'Which shell do you use?'
        d['selftext_html'] = '<!-- SC_OFF --><div class="md"><p>Which shell do you use?</p></div><!-- SC_ON -->'
        d['poll_data'] = {'options': [{'id': '1', 'text': 'Phosh', 'vote_count': 120}, {'id': '2', 'text': 'Plasma Mobile', 'vote_count': 64}, {'id': '3', 'text': 'Sxmo', 'vote_count': 31}],
                          'total_vote_count': 215, 'voting_end_timestamp': (NOW - 3600) * 1000, 'user_selection': None}
    elif kind == 'crosspost':
        orig = post(90 + i, 'mountainpics', 'image', 'The original mountain picture', img='mountain2.png')
        d.update(domain='reddit.com', crosspost_parent_list=[orig], url=orig['url'])
    if kw.get('promoted'):
        d['promoted'] = True
    return d


POSTS = [
    post(0, 'pinephones', 'self', 'Weekly thread: what runs on your phone?', text='Tell us!', flair='Megathread'),
    post(1, 'gtkdev', 'self', 'Markdown test: everything Reddit can render', html=MD_HTML, text='markdown', flair='Discussion'),
    post(2, 'mountainpics', 'image', 'Sunrise over the ridge [4000x3000]', img='mountain.png'),
    post(3, 'mountainpics', 'gallery', 'Three days in the valley (gallery)', imgs=['mountain.png', 'mountain2.png', 'mountain3.png']),
    post(4, 'pinephones', 'video', 'Booting a phone in 10 seconds (video with sound)'),
    post(5, 'gtkdev', 'link', 'An article about adaptive layouts'),
    post(6, 'pinephones', 'poll', 'Poll: which phone shell?'),
    post(7, 'gtkdev', 'crosspost', 'Crossposting this view'),
    post(8, 'mountainpics', 'image', 'Spoiler: the summit view', img='mountain3.png', spoiler=True),
    post(9, 'spicyart', 'image', 'An NSFW-marked painting', img='mountain2.png'),
    post(10, 'gtkdev', 'self', 'This is an ad and must never show', promoted=True),
    post(11, 'pinephones', 'self', 'Battery tips for a full day', text='Turn off what you do not use.'),
] + [post(20 + k, 'gtkdev', 'self', f'Older post number {k + 1}', text='Page two content.') for k in range(14)]


def comment(cid, parent, body, depth, author='replier', replies=None, **kw):
    return {'kind': 't1', 'data': {
        'id': cid, 'name': f't1_{cid}', 'parent_id': parent, 'link_id': 't3_p1', 'author': author, 'body': body,
        'body_html': f'<div class="md"><p>{kw.get("html", body)}</p></div>', 'score': kw.get('score', 12), 'score_hidden': False,
        'created_utc': NOW - 1800, 'likes': None, 'saved': False, 'stickied': False, 'locked': False, 'distinguished': kw.get('dist'),
        'is_submitter': author == 'alex_test', 'depth': depth, 'collapsed': False, 'author_flair_text': kw.get('flair', ''),
        'permalink': f'/r/gtkdev/comments/p1/post_1/{cid}/', 'subreddit': 'gtkdev', 'link_title': 'Markdown test',
        'replies': {'kind': 'Listing', 'data': {'children': replies or []}} if replies else ''}}


def comment_tree():
    deep = comment('d5', 't1_d4', 'Five levels down.', 5)
    for k in range(4, 0, -1):
        deep = comment(f'd{k}', f't1_d{k - 1}' if k > 1 else 't1_c1', f'Level {k} reply.', k, replies=[deep])
    return [
        comment('c0', 't3_p1', 'Please keep it friendly.', 0, author='modperson', dist='moderator', flair='Mod'),
        comment('c1', 't3_p1', 'Great test post!', 0, author='alex_test', replies=[deep, comment('c1b', 't1_c1', 'Agreed.', 1, html='Agreed, <span class="md-spoiler-text">with a spoiler</span>.')]),
        comment('c2', 't3_p1', 'A comment with a picture:', 0, html=f'A comment with a picture:</p><p><a href="{BASE}/img/mountain.png">picture</a>'),
        comment('c3', 't3_p1', 'Third top comment', 0, replies=[{'kind': 'more', 'data': {'id': 'm1', 'name': 't1_m1', 'parent_id': 't1_c3', 'count': 2, 'depth': 1, 'children': ['x1', 'x2']}}]),
        {'kind': 'more', 'data': {'id': 'm2', 'name': 't1_m2', 'parent_id': 't3_p1', 'count': 3, 'depth': 0, 'children': ['y1', 'y2', 'y3']}},
    ]


def listing(items, after=None):
    return {'kind': 'Listing', 'data': {'after': after, 'before': None, 'children': items}}


def page_of(posts, q):
    after = q.get('after', [None])[0]
    start = 0
    if after:
        names = [p['name'] for p in posts]
        start = names.index(after) + 1 if after in names else len(posts)
    limit = int(q.get('limit', ['25'])[0])
    chunk = posts[start:start + min(limit, 12)]
    nxt = chunk[-1]['name'] if start + len(chunk) < len(posts) and chunk else None
    return listing([{'kind': 't3', 'data': p} for p in chunk], nxt)


def sub_thing(name):
    s = SUBS[name]
    return {'kind': 't5', 'data': {'display_name': name, 'name': f't5_{name}', 'title': s['title'], 'public_description': s['public_description'],
            'description_html': '<!-- SC_OFF --><div class="md"><h2>Sidebar</h2><p>Be nice. See the <a href="/r/' + name + '/wiki">wiki</a>.</p></div><!-- SC_ON -->',
            'subscribers': s['subscribers'], 'active_user_count': s['active_user_count'], 'community_icon': f'{BASE}/img/{s["icon"]}',
            'banner_background_image': f'{BASE}/img/{s["banner"]}' if s['banner'] else '', 'user_is_subscriber': name != 'spicyart',
            'over18': s['nsfw'], 'created_utc': NOW - 86400 * 2000, 'subreddit_type': 'public', 'submission_type': 'any', 'allow_images': True,
            'submit_text': 'Read the rules before posting.' if name == 'gtkdev' else ''}}


INBOX = [
    {'kind': 't4', 'data': {'id': 'msg1', 'name': 't4_msg1', 'author': 'friendly_user', 'dest': 'alex_test', 'subject': 'Hello there', 'body': 'Thanks for the help yesterday!',
                            'body_html': '<!-- SC_OFF --><div class="md"><p>Thanks for the help <strong>yesterday</strong>!</p></div><!-- SC_ON -->', 'created_utc': NOW - 600, 'new': True, 'was_comment': False, 'replies': ''}},
    {'kind': 't1', 'data': {'id': 'r1', 'name': 't1_r1', 'author': 'replier', 'subject': 'comment reply', 'body': 'I replied to your comment.', 'body_html': '<div class="md"><p>I replied to your comment.</p></div>',
                            'created_utc': NOW - 1200, 'new': True, 'was_comment': True, 'context': '/r/gtkdev/comments/p1/post_1/c1b/?context=3', 'link_title': 'Markdown test', 'subreddit': 'gtkdev', 'type': 'comment_reply', 'likes': None, 'score': 3}},
    {'kind': 't1', 'data': {'id': 'r2', 'name': 't1_r2', 'author': 'mentioner', 'subject': 'username mention', 'body': 'Hey u/alex_test look at this', 'body_html': '<div class="md"><p>Hey <a href="/u/alex_test">u/alex_test</a> look at this</p></div>',
                            'created_utc': NOW - 5000, 'new': False, 'was_comment': True, 'context': '/r/pinephones/comments/p0/post_0/r2/?context=3', 'link_title': 'Weekly thread', 'subreddit': 'pinephones', 'type': 'username_mention'}},
]


class H(BaseHTTPRequestHandler):
    protocol_version = 'HTTP/1.1'

    def log_message(self, *a):
        pass

    def send(self, code, body=b'', ctype='application/json', extra=None):
        if isinstance(body, (dict, list)):
            body = json.dumps(body).encode()
        elif isinstance(body, str):
            body = body.encode()
        self.send_response(code)
        self.send_header('Content-Type', ctype)
        self.send_header('Content-Length', str(len(body)))
        for k, v in (extra or {}).items():
            self.send_header(k, v)
        self.end_headers()
        if self.command != 'HEAD':
            self.wfile.write(body)

    def body(self):
        n = int(self.headers.get('Content-Length') or 0)
        return self.rfile.read(n) if n else b''

    def form(self):
        return {k: v[0] for k, v in urllib.parse.parse_qs(self.body().decode(errors='replace')).items()}

    def rate(self):
        if time.time() > state['reset_at']:
            state['used'] = 0
            state['reset_at'] = time.time() + 600
        state['used'] += 1
        return {'X-Ratelimit-Used': str(state['used']), 'X-Ratelimit-Remaining': f'{max(0, 100 - state["used"]):.1f}', 'X-Ratelimit-Reset': str(int(state['reset_at'] - time.time()))}

    def authed(self):
        a = self.headers.get('Authorization', '')
        if not a.startswith('bearer ') and not a.startswith('Bearer '):
            return None
        t = tokens.get(a[7:])
        if not t or t[1] < time.time():
            return None
        return t[0]

    def static(self, path):
        # /img/<name> from the data folder itself, /hls/<name> from its hls folder.
        rel = path.lstrip('/')
        rel = rel.split('/', 1)[1] if rel.startswith('img/') else rel
        f = os.path.join(DATA, rel)
        f = os.path.realpath(f)
        if not f.startswith(os.path.realpath(DATA)) or not os.path.isfile(f):
            return self.send(404, {'message': 'Not Found'})
        ctype = {'.png': 'image/png', '.jpg': 'image/jpeg', '.m3u8': 'application/vnd.apple.mpegurl', '.ts': 'video/mp2t', '.m4s': 'video/iso.segment', '.mp4': 'video/mp4'}.get(os.path.splitext(f)[1], 'application/octet-stream')
        self.send(200, open(f, 'rb').read(), ctype)

    def do_HEAD(self):
        self.do_GET()

    def do_GET(self):
        u = urllib.parse.urlparse(self.path)
        q = urllib.parse.parse_qs(u.query)
        p = u.path.rstrip('/') or '/'
        if p.startswith('/img/') or p.startswith('/hls/'):
            return self.static(p)
        if p == '/_log':
            return self.send(200, log)
        if p == '/api/v1/authorize.compact':
            if q.get('client_id', [''])[0] != CLIENT:
                return self.send(400, 'bad client id', 'text/plain')
            loc = q['redirect_uri'][0] + '?' + urllib.parse.urlencode({'state': q.get('state', [''])[0], 'code': 'goodcode'})
            return self.send(302, '', 'text/plain', {'Location': loc})
        who = self.authed()
        if not who:
            return self.send(401, {'message': 'Unauthorized', 'error': 401})
        rl = self.rate()
        user = who == 'user'

        def ok(v):
            self.send(200, v, extra=rl)

        if p == '/api/v1/me':
            return ok({'name': 'alex_test', 'id': 'abc123', 'icon_img': f'{BASE}/img/avatar.png', 'link_karma': 1234, 'comment_karma': 5678, 'created_utc': NOW - 86400 * 900} if user else {'error': 403})
        m = re.fullmatch(r'/comments/(\w+)(?:/_/(\w+))?', p)
        if m:
            pid = m.group(1)
            pst = next((x for x in POSTS if x['id'] == pid), POSTS[1])
            tree = comment_tree() if pid == 'p1' else [comment('z1', f't3_{pid}', 'Nice!', 0)]
            if m.group(2):
                tree = [c for c in tree if c['data'].get('id') == 'c1'] or tree[:1]
            return ok([listing([{'kind': 't3', 'data': pst}]), listing(tree)])
        if p == '/api/morechildren':
            kids = q.get('children', [''])[0].split(',')
            things = []
            for k in kids:
                parent = 't1_c3' if k.startswith('x') else 't3_p1'
                things.append(comment(k, parent, f'Loaded later: {k}', 1 if k.startswith('x') else 0))
            if kids and kids[0] == 'y1':
                things.append(comment('y1r', 't1_y1', 'A reply to a loaded comment.', 1))
            return ok({'json': {'errors': [], 'data': {'things': things}}})
        if p in ('/best', '/hot', '/new', '/top', '/rising', '/controversial'):
            return ok(page_of(POSTS, q))
        m = re.fullmatch(r'/r/([\w+]+)(?:/(hot|new|top|rising|controversial|best))?', p)
        if m:
            name = m.group(1).lower()
            if name in ('popular', 'all'):
                return ok(page_of(POSTS, q))
            if name not in SUBS:
                return self.send(404, {'message': 'Not Found', 'error': 404}, extra=rl)
            return ok(page_of([x for x in POSTS if x['subreddit'] == name], q))
        m = re.fullmatch(r'/r/(\w+)/about', p)
        if m:
            name = m.group(1).lower()
            return ok(sub_thing(name)) if name in SUBS else self.send(404, {'message': 'Not Found'}, extra=rl)
        if re.fullmatch(r'/r/\w+/about/rules', p):
            return ok({'rules': [{'short_name': 'Be kind', 'description': 'No insults or harassment.', 'violation_reason': 'Not kind', 'kind': 'all'},
                                 {'short_name': 'Stay on topic', 'description': 'Posts must be about the community.', 'violation_reason': 'Off topic', 'kind': 'link'}],
                       'site_rules': ['Spam', 'Personal information', 'Threatening violence']})
        if re.fullmatch(r'/r/\w+/api/link_flair_v2', p):
            return ok([{'id': 'f1', 'text': 'Discussion', 'background_color': '#335', 'text_editable': False}, {'id': 'f2', 'text': 'Question', 'background_color': '', 'text_editable': False}])
        if p == '/subreddits/mine/subscriber':
            return ok(listing([sub_thing(n) for n in SUBS if n != 'spicyart'])) if user else self.send(403, {'message': 'Forbidden'}, extra=rl)
        if p == '/subreddits/popular':
            return ok(listing([sub_thing(n) for n in SUBS]))
        if p == '/api/multi/mine':
            return ok([{'kind': 'LabeledMulti', 'data': {'name': 'phones', 'display_name': 'Phones and GTK', 'path': '/user/alex_test/m/phones/', 'subreddits': [{'name': 'gtkdev'}, {'name': 'pinephones'}], 'visibility': 'private'}}])
        m = re.fullmatch(r'/user/(\w+)/m/(\w+)(?:/(\w+))?', p)
        if m:
            return ok(page_of([x for x in POSTS if x['subreddit'] in ('gtkdev', 'pinephones')], q))
        m = re.fullmatch(r'/user/(\w+)/about', p)
        if m:
            return ok({'kind': 't2', 'data': {'name': m.group(1), 'id': 'u' + m.group(1)[:4], 'icon_img': f'{BASE}/img/avatar.png', 'link_karma': 4321, 'comment_karma': 8765, 'created_utc': NOW - 86400 * 1500,
                                              'subreddit': {'public_description': 'Just a test account.', 'over_18': False}}})
        m = re.fullmatch(r'/user/(\w+)/(overview|submitted|comments|saved|upvoted|hidden)', p)
        if m:
            what = m.group(2)
            if what == 'comments':
                return ok(listing([c for c in comment_tree() if c['kind'] == 't1'][:3]))
            items = [{'kind': 't3', 'data': POSTS[1]}, comment_tree()[1], {'kind': 't3', 'data': POSTS[2]}]
            return ok(listing(items))
        if p in ('/search', ) or re.fullmatch(r'/r/\w+/search', p):
            kind = q.get('type', ['link'])[0]
            term = q.get('q', [''])[0].lower()
            if kind == 'sr':
                return ok(listing([sub_thing(n) for n in SUBS if term[:3] in n or term in SUBS[n]['title'].lower()] or [sub_thing('gtkdev')]))
            if kind == 'user':
                return ok(listing([{'kind': 't2', 'data': {'name': 'gtk_fan', 'id': 'g1', 'link_karma': 10, 'comment_karma': 20, 'icon_img': f'{BASE}/img/avatar.png'}}]))
            return ok(page_of([x for x in POSTS if term in x['title'].lower()] or POSTS[:3], q))
        if p == '/api/subreddit_autocomplete_v2':
            term = q.get('query', [''])[0].lower()
            return ok(listing([sub_thing(n) for n in SUBS if n.startswith(term)]))
        m = re.fullmatch(r'/message/(\w+)', p)
        if m:
            which = m.group(1)
            if not user:
                return self.send(403, {'message': 'Forbidden'}, extra=rl)
            sel = {'unread': [x for x in INBOX if x['data']['new']], 'messages': INBOX[:1], 'comments': INBOX[1:2], 'selfreply': [], 'mentions': INBOX[2:], 'sent': []}.get(which, INBOX)
            return ok(listing(sel))
        if p == '/prefs/blocked':
            return ok({'kind': 'UserList', 'data': {'children': [{'name': 'pesky_user', 'id': 't2_x'}]}})
        return self.send(404, {'message': 'Not Found', 'error': 404}, extra=rl)

    def do_DELETE(self):
        if not self.authed():
            return self.send(401, {'message': 'Unauthorized'})
        log.append({'method': 'DELETE', 'path': self.path})
        self.send(200, {}, extra=self.rate())

    def do_PUT(self):
        if not self.authed():
            return self.send(401, {'message': 'Unauthorized'})
        log.append({'method': 'PUT', 'path': self.path, 'form': self.form()})
        self.send(200, {}, extra=self.rate())

    def do_PATCH(self):
        if not self.authed():
            return self.send(401, {'message': 'Unauthorized'})
        log.append({'method': 'PATCH', 'path': self.path, 'json': json.loads(self.body() or b'{}')})
        self.send(200, {}, extra=self.rate())

    def do_POST(self):
        u = urllib.parse.urlparse(self.path)
        p = u.path.rstrip('/')
        if p == '/api/v1/access_token':
            import base64
            a = self.headers.get('Authorization', '')
            cid = base64.b64decode(a[6:]).decode().split(':')[0] if a.startswith('Basic ') else ''
            f = self.form()
            if cid != CLIENT:
                return self.send(401, {'message': 'Unauthorized', 'error': 401})
            g = f.get('grant_type')
            state['n'] += 1
            if g == 'https://oauth.reddit.com/grants/installed_client':
                if len(f.get('device_id', '')) < 20:
                    return self.send(400, {'error': 'invalid_request'})
                t = f'app-{state["n"]}'
                tokens[t] = ('app', time.time() + TOKEN_SECONDS)
                log.append({'token': 'installed_client'})
                return self.send(200, {'access_token': t, 'token_type': 'bearer', 'expires_in': TOKEN_SECONDS, 'scope': '*'})
            if g == 'authorization_code':
                if f.get('code') not in issued_codes or f.get('redirect_uri') != 'http://127.0.0.1:65010/authorize_callback':
                    return self.send(200, {'error': 'invalid_grant'})
                t = f'user-{state["n"]}'
                tokens[t] = ('user', time.time() + TOKEN_SECONDS)
                log.append({'token': 'authorization_code'})
                return self.send(200, {'access_token': t, 'token_type': 'bearer', 'expires_in': TOKEN_SECONDS, 'refresh_token': 'refresh-1', 'scope': 'identity read'})
            if g == 'refresh_token':
                if f.get('refresh_token') not in refresh_tokens:
                    return self.send(400, {'error': 'invalid_grant'})
                t = f'user-{state["n"]}'
                tokens[t] = ('user', time.time() + TOKEN_SECONDS)
                log.append({'token': 'refresh_token'})
                return self.send(200, {'access_token': t, 'token_type': 'bearer', 'expires_in': TOKEN_SECONDS, 'scope': 'identity read'})
            return self.send(400, {'error': 'unsupported_grant_type'})
        if p == '/api/v1/revoke_token':
            f = self.form()
            refresh_tokens.discard(f.get('token'))
            log.append({'revoke': f.get('token_type_hint')})
            return self.send(204)
        if p == '/upload':
            data = self.body()
            log.append({'upload_bytes': len(data), 'has_key': b'name="key"' in data})
            return self.send(201, f'<?xml version="1.0"?><PostResponse><Location>{BASE}/img/uploaded.png</Location><Key>u/abc.png</Key></PostResponse>', 'application/xml')
        who = self.authed()
        if not who:
            return self.send(401, {'message': 'Unauthorized', 'error': 401})
        rl = self.rate()
        f = self.form()
        log.append({'method': 'POST', 'path': p, 'form': f})

        def ok(v=None):
            self.send(200, v if v is not None else {}, extra=rl)

        if who != 'user':
            return self.send(403, {'message': 'Forbidden', 'error': 403}, extra=rl)
        if p == '/api/comment':
            text = f.get('text', '')
            esc = text.replace('&', '&amp;').replace('<', '&lt;')
            return ok({'json': {'errors': [], 'data': {'things': [{'kind': 't1', 'data': {'id': 'new1', 'name': 't1_new1', 'parent_id': f.get('thing_id'), 'author': 'alex_test', 'body': text,
                       'body_html': f'<div class="md"><p>{esc}</p></div>', 'score': 1, 'likes': True, 'created_utc': int(time.time()), 'replies': '', 'is_submitter': False, 'permalink': '/r/gtkdev/comments/p1/post_1/new1/'}}]}}})
        if p == '/api/editusertext':
            text = f.get('text', '')
            return ok({'json': {'errors': [], 'data': {'things': [{'kind': 't1', 'data': {'body': text, 'body_html': f'<div class="md"><p>{text}</p></div>'}}]}}})
        if p == '/api/submit':
            if not f.get('title'):
                return ok({'json': {'errors': [['NO_TEXT', 'we need something here', 'title']]}})
            return ok({'json': {'errors': [], 'data': {'url': 'https://www.reddit.com/r/gtkdev/comments/p1/markdown_test/', 'id': 'p1', 'name': 't3_p1'}}})
        if p == '/api/media/asset.json':
            return ok({'args': {'action': f'//127.0.0.1:{PORT}/upload', 'fields': [{'name': 'key', 'value': 'u/abc.png'}, {'name': 'acl', 'value': 'public-read'}, {'name': 'Content-Type', 'value': f.get('mimetype', '')}]},
                       'asset': {'asset_id': 'abc', 'websocket_url': 'wss://example.invalid'}})
        if p == '/api/compose':
            return ok({'json': {'errors': []}})
        return ok()


if __name__ == '__main__':
    srv = ThreadingHTTPServer(('127.0.0.1', PORT), H)
    print(f'mock on {BASE} (data {DATA})', flush=True)
    srv.serve_forever()
