#!/usr/bin/env python3
"""Pictures and films of the CourseCraft editor for the documentation. Linux only.

A studio is the app on a virtual screen of its own, 1280 x 800 points at double resolution, in
English and in the light theme. It has its own settings folder, no access to the desktop's file
dialogs, and no sound. All positions are in points: what `look` shows is 1280 x 800, so a position
read on it is the one to use.

  capture.py STUDIO start COURSE        open a course (a folder, course.json or .ccraft); a copy is opened
  capture.py STUDIO start               open the app on its start page
  capture.py STUDIO do ACTION...        act on the app
  capture.py STUDIO look [FILE]         picture of the screen to find positions, 1280 x 800
  capture.py STUDIO shot OUT.webp [CROP] [MARK...]
  capture.py STUDIO film OUT.mp4 [CROP] [poster=SECONDS] ACTION...
  capture.py STUDIO stop
  capture.py - window NAME OUT.webp [COURSE] [CROP] [MARK...] [-- SNAPSHOT-EDITOR OPTIONS]
  capture.py - player SLIDE OUT.webp COURSE [CROP] [MARK...] [-- SNAPSHOT-PLAYER OPTIONS]
  capture.py - windows                  names for `window` (use `editor` for the plain editor)

STUDIO  a number from 1 to 9; two people never share one
CROP    crop=X,Y,W,H in points; without it, the app's window without its title bar
MARK    1@X,Y a numbered dot; box@X,Y,W,H a frame around something
ACTION  click X Y | rclick X Y | dbl X Y | move X Y | drag X1 Y1 X2 Y2 | scroll N | key ctrl+k |
        type TEXT | wait SECONDS
"""
import os, pathlib, secrets, shutil, signal, stat, subprocess as sp, sys, tempfile, time

ROOT = pathlib.Path(__file__).resolve().parents[2]
APP, CLI = ROOT / 'target/release/coursecraft', ROOT / 'target/release/coursecraft-cli'
W, H, SCALE = 1280, 800, 2
PREFS = '{"theme":"light","language":"en","coach_marks_done":true,"auto_check_updates":false,"automation_enabled":false}'


def fail(message):
    sys.exit(f'capture: {message}')


# Pictures

def finish(image, out, crop, marks):
    """Crop, draw the marks and save. `image` is at double resolution."""
    from PIL import Image, ImageDraw, ImageFont
    image = image.convert('RGB')
    draw = ImageDraw.Draw(image)
    fonts = [f for f in ('/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf',) if os.path.exists(f)]
    font = ImageFont.truetype(fonts[0], 26) if fonts else ImageFont.load_default(26)
    for mark in marks:
        kind, at = mark.split('@')
        v = [float(n) * SCALE for n in at.split(',')]
        if kind == 'box':
            x, y, w, h = v
            draw.rounded_rectangle((x - 6, y - 6, x + w + 6, y + h + 6), 14, outline='#fff', width=9)
            draw.rounded_rectangle((x - 4, y - 4, x + w + 4, y + h + 4), 12, outline='#141414', width=5)
        else:
            x, y = v
            draw.ellipse((x - 25, y - 25, x + 25, y + 25), fill='#fff')
            draw.ellipse((x - 21, y - 21, x + 21, y + 21), fill='#141414')
            draw.text((x, y), kind, font=font, fill='#fff', anchor='mm')
    if crop:
        x, y, w, h = [round(n * SCALE) for n in crop]
        image = image.crop((x, y, min(x + w, image.width), min(y + h, image.height)))
    out = pathlib.Path(out)
    out.parent.mkdir(parents=True, exist_ok=True)
    image.save(out, quality=84, method=6)
    print(f'{out}  {image.width}x{image.height}  {out.stat().st_size // 1024} KB')


def split(args):
    """(crop, marks, rest) of the arguments after a file name."""
    crop, marks, rest = None, [], []
    for a in args:
        if a.startswith('crop='):
            crop = [float(n) for n in a[5:].split(',')]
        elif '@' in a and (a.startswith('box@') or a.split('@')[0].isdigit()):
            marks.append(a)
        else:
            rest.append(a)
    return crop, marks, rest


def headless(command, name, args):
    from PIL import Image
    extra = args[args.index('--') + 1:] if '--' in args else []
    out, *args = args[:args.index('--')] if '--' in args else args
    crop, marks, rest = split(args)
    line = [CLI, command, *rest, '--scale', str(SCALE), *extra]
    if command == 'snapshot-editor':
        line += ['--theme', 'light'] + (['--window', name] if name != 'editor' else [])
        if '--size' not in extra:
            line += ['--size', f'{W}x{H}']
    else:
        line += ['--slide', name]
    # English, whatever the language and the settings of who runs this.
    with tempfile.TemporaryDirectory() as config:
        env = {**os.environ, 'LANG': 'en_US.UTF-8', 'LC_ALL': 'en_US.UTF-8', 'LANGUAGE': 'en', 'XDG_CONFIG_HOME': config}
        png = f'{config}/picture.png'
        sp.run([*line, '-o', png], check=True, stdout=sp.DEVNULL, env=env)
        finish(Image.open(png), out, crop, marks)


# A studio

class Studio:
    def __init__(self, n):
        if n not in '123456789' or len(n) != 1:
            fail('the studio is a number from 1 to 9')
        self.display = f':{80 + int(n)}'
        self.dir = pathlib.Path(tempfile.gettempdir()) / f'coursecraft-studio-{os.getuid()}-{n}'
        self.private()
        self.cookie = self.dir / 'xauthority'
        self.env = {k: v for k, v in os.environ.items() if k != 'WAYLAND_DISPLAY'}
        self.env.update(
            DISPLAY=self.display, XAUTHORITY=str(self.cookie), WINIT_X11_SCALE_FACTOR=str(SCALE), LANG='en_US.UTF-8', LC_ALL='en_US.UTF-8', LANGUAGE='en',
            XDG_CONFIG_HOME=f'{self.dir}/config', XDG_DATA_HOME=f'{self.dir}/data', XDG_CACHE_HOME=f'{self.dir}/cache',
            # No portals, no browser, no sound: nothing may reach the desktop of who runs this.
            DBUS_SESSION_BUS_ADDRESS='unix:path=/dev/null', BROWSER='true', PULSE_SERVER='unix:/dev/null',
        )

    def private(self):
        """The studio's folder, which only this user can open. Its name is known, so another user may have made it first."""
        try:
            self.dir.mkdir(mode=0o700)
        except FileExistsError:
            pass
        at = self.dir.lstat()
        if not stat.S_ISDIR(at.st_mode) or at.st_uid != os.getuid() or at.st_mode & 0o077:
            fail(f'{self.dir} is not a private folder of yours: remove it and start again')

    def running(self, name):
        """The process id of a program of this studio, or None if it is gone or is now something else."""
        program = {'app': APP.name, 'wm': 'metacity', 'screen': 'Xvfb'}[name]
        try:
            pid = int((self.dir / f'{name}.pid').read_text())
            proc = pathlib.Path(f'/proc/{pid}')
            first = proc.joinpath('cmdline').read_bytes().split(b'\0')[0].decode()
            mine = pid > 1 and proc.stat().st_uid == os.getuid() and pathlib.Path(first).name == program
        except (OSError, ValueError):
            return None
        return pid if mine else None

    def spawn(self, name, *line, keep=()):
        with open(self.dir / f'{name}.log', 'w') as log:
            p = sp.Popen([str(a) for a in line], env=self.env, stdout=log, stderr=log, stdin=sp.DEVNULL, start_new_session=True,
                         pass_fds=keep)
        (self.dir / f'{name}.pid').write_text(str(p.pid))
        return p

    def stop(self, *names):
        for name in names or ('app', 'wm', 'screen'):
            if pid := self.running(name):
                try:
                    os.kill(pid, signal.SIGTERM)
                except ProcessLookupError:
                    pass
            (self.dir / f'{name}.pid').unlink(missing_ok=True)
        time.sleep(0.5)

    def start(self, course=None):
        for tool in ('Xvfb', 'xauth', 'metacity', 'wmctrl', 'ffmpeg'):
            shutil.which(tool) or fail(f'{tool} is not installed')
        if not self.running('screen'):
            # Without a cookie, any user of this computer could watch the screen and type on it.
            self.cookie.unlink(missing_ok=True)
            self.cookie.touch(mode=0o600)
            sp.run(['xauth', '-q', '-f', self.cookie], input=f'add {self.display} . {secrets.token_hex(16)}\n', text=True, check=True)
            # The screen itself says when it listens and on which number. If the number is taken it says nothing and
            # ends, and the app must not open on a screen that belongs to someone else.
            ready, tell = os.pipe()
            self.spawn('screen', 'Xvfb', self.display, '-displayfd', tell, '-auth', self.cookie, '-nolisten', 'tcp',
                       '-screen', '0', f'{W * SCALE}x{H * SCALE}x24', '+extension', 'GLX', keep=(tell,))
            os.close(tell)
            with open(ready) as says:
                number = says.readline().strip()
            if f':{number}' != self.display:
                self.stop('screen')
                fail(f'the screen {self.display} did not start, perhaps because it is in use: see {self.dir}/screen.log')
            self.spawn('wm', 'metacity')
            time.sleep(0.5)
        self.stop('app')
        prefs = self.dir / 'config/coursecraft/prefs.json'
        prefs.parent.mkdir(parents=True, exist_ok=True)
        prefs.write_text(PREFS)
        opened = []
        if course:
            course = pathlib.Path(course)
            shutil.rmtree(self.dir / 'course', ignore_errors=True)
            if course.suffix == '.ccraft':
                (self.dir / 'course').mkdir()
                opened = [shutil.copy(course, self.dir / 'course')]
            else:
                folder = course if course.is_dir() else course.parent
                shutil.copytree(folder, self.dir / 'course')
                opened = [self.dir / 'course/course.json']
        app = self.spawn('app', APP, '--renderer', 'gl', *opened)
        for _ in range(60):
            if b'CourseCraft' in sp.run(['wmctrl', '-l'], env=self.env, capture_output=True).stdout:
                break
            if app.poll() is not None:
                fail(f'the app stopped: see {self.dir}/app.log')
            time.sleep(0.5)
        time.sleep(1.5)
        sp.run(['wmctrl', '-r', 'CourseCraft', '-b', 'add,maximized_vert,maximized_horz'], env=self.env)
        time.sleep(1.5)

    def connect(self):
        self.running('screen') or fail('this studio is not open: use start')
        from Xlib import display
        os.environ['XAUTHORITY'] = str(self.cookie)
        self.x = display.Display(self.display)
        self.root = self.x.screen().root

    def grab(self):
        from PIL import Image
        from Xlib import X
        g = self.root.get_geometry()
        raw = self.root.get_image(0, 0, g.width, g.height, X.ZPixmap, 0xffffffff)
        return Image.frombytes('RGB', (g.width, g.height), raw.data, 'raw', 'BGRX')

    def window(self):
        """The window in front without its title bar, in points."""
        w = self.x.create_resource_object('window', self.root.get_full_property(self.x.intern_atom('_NET_ACTIVE_WINDOW'), 0).value[0])
        g, at = w.get_geometry(), w.translate_coords(self.root, 0, 0)
        return [abs(at.x) / SCALE, abs(at.y) / SCALE, g.width / SCALE, g.height / SCALE]

    def act(self, actions):
        from Xlib import X, XK
        from Xlib.ext import xtest
        x, a = self.x, list(actions)
        names = dict(ctrl='Control_L', shift='Shift_L', alt='Alt_L', enter='Return', esc='Escape', tab='Tab', up='Up', down='Down',
                     left='Left', right='Right', home='Home', end='End', backspace='BackSpace', pageup='Prior', pagedown='Next')
        names['del'] = 'Delete'
        signs = {' ': 'space', '.': 'period', ',': 'comma', '-': 'minus', "'": 'apostrophe', '/': 'slash', '?': 'question', '!': 'exclam',
                 ':': 'colon', ';': 'semicolon', '=': 'equal', '_': 'underscore', '%': 'percent', '(': 'parenleft', ')': 'parenright',
                 '+': 'plus', '*': 'asterisk', '"': 'quotedbl', '&': 'ampersand', '#': 'numbersign', '@': 'at', '<': 'less', '>': 'greater'}

        def send(kind, detail=0, **at):
            xtest.fake_input(x, kind, detail, **at)
            x.sync()

        def glide(px, py, seconds):
            q = self.root.query_pointer()
            x0, y0, x1, y1 = q.root_x, q.root_y, float(px) * SCALE, float(py) * SCALE
            steps = max(1, int(seconds * 60))
            for i in range(1, steps + 1):
                k = i / steps
                k = k * k * (3 - 2 * k)
                send(X.MotionNotify, x=round(x0 + (x1 - x0) * k), y=round(y0 + (y1 - y0) * k))
                time.sleep(1 / 60)

        def click(button=1):
            send(X.ButtonPress, button)
            time.sleep(0.06)
            send(X.ButtonRelease, button)
            time.sleep(0.08)

        def code(name):
            sym = XK.string_to_keysym(name)
            c = x.keysym_to_keycode(sym)
            c or fail(f'no key for {name}')
            return c, x.keycode_to_keysym(c, 0) != sym

        def press(codes):
            for c in codes:
                send(X.KeyPress, c)
                time.sleep(0.02)
            for c in reversed(codes):
                send(X.KeyRelease, c)
                time.sleep(0.02)

        while a:
            o = a.pop(0)
            if o in ('click', 'rclick', 'dbl'):
                glide(a.pop(0), a.pop(0), 0.35)
                click(3 if o == 'rclick' else 1)
                if o == 'dbl':
                    click()
            elif o == 'move':
                glide(a.pop(0), a.pop(0), 0.6)
            elif o == 'drag':
                glide(a.pop(0), a.pop(0), 0.4)
                send(X.ButtonPress, 1)
                time.sleep(0.15)
                glide(a.pop(0), a.pop(0), 1.1)
                time.sleep(0.2)
                send(X.ButtonRelease, 1)
            elif o == 'scroll':
                n = int(a.pop(0))
                for _ in range(abs(n)):
                    click(5 if n > 0 else 4)
            elif o == 'key':
                press([code(names.get(k, signs.get(k, k)))[0] for k in a.pop(0).split('+')])
            elif o == 'type':
                for ch in a.pop(0):
                    c, shift = code(signs.get(ch, ch))
                    press([code('Shift_L')[0], c] if shift else [c])
                    time.sleep(0.03)
            elif o == 'wait':
                time.sleep(float(a.pop(0)))
            else:
                fail(f'unknown action {o}')
        time.sleep(0.4)

    def film(self, out, args):
        poster = next((a for a in args if a.startswith('poster=')), 'poster=0')
        crop = next((a for a in args if a.startswith('crop=')), None)
        actions = [a for a in args if a not in (poster, crop)]
        x, y, w, h = [float(n) for n in crop[5:].split(',')] if crop else self.window()
        # H.264 wants even sizes.
        px = [round(n * SCALE) // 2 * 2 for n in (x, y, min(w, W - x), min(h, H - y))]
        raw = self.dir / 'film.mkv'
        rec = sp.Popen(['ffmpeg', '-y', '-loglevel', 'error', '-f', 'x11grab', '-framerate', '25', '-video_size', f'{px[2]}x{px[3]}', '-i',
                        f'{self.display}+{px[0]},{px[1]}', '-c:v', 'libx264', '-preset', 'ultrafast', '-qp', '8', raw], env=self.env, stdin=sp.DEVNULL)
        time.sleep(1)
        self.act(actions)
        time.sleep(0.6)
        rec.send_signal(signal.SIGINT)
        rec.wait()
        out = pathlib.Path(out)
        out.parent.mkdir(parents=True, exist_ok=True)
        width = min(1600, px[2])
        sp.run(['ffmpeg', '-y', '-loglevel', 'error', '-ss', '0.4', '-i', raw, '-vf', f'scale={width}:-2:flags=lanczos', '-c:v', 'libx264',
                '-preset', 'slow', '-crf', '27', '-pix_fmt', 'yuv420p', '-an', '-movflags', '+faststart', out], check=True)
        sp.run(['ffmpeg', '-y', '-loglevel', 'error', '-ss', poster[7:], '-i', out, '-frames:v', '1', '-quality', '82', out.with_suffix('.webp')], check=True)
        seconds = sp.run(['ffprobe', '-v', 'error', '-show_entries', 'format=duration', '-of', 'csv=p=0', out], capture_output=True, text=True).stdout.strip()
        print(f'{out}  {seconds} s  {out.stat().st_size // 1024} KB, with its poster {out.with_suffix(".webp").name}')


def main(argv):
    if len(argv) < 2:
        fail(__doc__)
    who, what, *args = argv
    if what == 'windows':
        return sp.run([CLI, 'snapshot-editor', '--list-windows'])
    if what == 'window':
        return headless('snapshot-editor', args[0], args[1:])
    if what == 'player':
        return headless('snapshot-player', args[0], args[1:])
    studio = Studio(who)
    if what == 'start':
        return studio.start(*args)
    if what == 'stop':
        return studio.stop()
    studio.connect()
    if what == 'do':
        studio.act(args)
    elif what == 'look':
        out = args[0] if args else str(studio.dir / 'look.png')
        studio.grab().resize((W, H)).save(out)
        print(out)
    elif what == 'shot':
        crop, marks, _ = split(args[1:])
        finish(studio.grab(), args[0], crop or studio.window(), marks)
    elif what == 'film':
        studio.film(args[0], args[1:])
    else:
        fail(f'unknown command {what}')


main(sys.argv[1:])
