exec(open(__file__.replace('zz_try','glass')).read().split("try:\n    wait(")[0])
import host
def cpu():
    t=0
    for pid in host.app_pids():
        try: f=open(f'/proc/{pid}/stat').read().rsplit(')',1)[1].split(); t+=int(f[11])+int(f[12])
        except Exception: pass
    return t/os.sysconf('SC_CLK_TCK')
def mem():
    t=0
    for pid in host.app_pids():
        try: t+=int(re.search(r'Pss:\s+(\d+)',open(f'/proc/{pid}/smaps_rollup').read()).group(1))
        except Exception: pass
    return t//1024
def idle(name):
    time.sleep(6); a=cpu(); time.sleep(15); print(name, f'{(cpu()-a)/15*100:.2f} % of a core, {mem()} MB', flush=True)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); wait(lambda: page_ws('tunes.html'), 15); time.sleep(4)
    for g in ('Off','Light','Full'):
        settings(glass=g, autoHide=False); idle('page '+g)
    bridge({'type': 'open', 'url': 'constellations://newtab'}); time.sleep(2)
    for g in ('Off','Light','Full'):
        settings(glass=g); idle('new tab '+g)
finally: kill(p)
