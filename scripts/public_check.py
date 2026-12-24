"""检查公开提交。仅读取 Git 对象和提交说明，不输出命中内容。"""
import os
import re
from functools import lru_cache
import subprocess
import sys
from pathlib import Path

BLOCKED = re.compile(
    r"(^|/)(pro|\.xpaste-dev|\.worktrees|\.claude|\.superpowers|\.agents|"
    r"\.env(?:\..*)?|AuthKey_[^/]+|[^/]+\.(?:local|p8|p12|pfx|pem|key|cer|"
    r"mobileprovision|provisionprofile|storekit|keychain-db|pkg|dmg|sqlite3?|db|log))(/|$)"
    r"|^docs/(?:mas/|(?:plans|specs)/.*(?:Mac-App-Store|上架|提审|内部|联调|英文.*功能适配))"
    r"|^scripts/mas/(?!build\.sh$|metadata\.py$)", re.I
)
RULES = {
    "内部规格编号": r"(?<![A-Za-z0-9])M3[0-4](?![0-9])",
    "本机用户路径": r"/[Uu]sers/[^/\s]+/|[a-z]:\\Users\\[^\\\s]+\\",
    "非公开文档": r"pro/(?:scripts|docs)/mas/|(?:上架|提审|内部|发行|审核)(?:资料|清单|验收|备注)",
    "签名材料": r"-----BEGIN (?:[A-Z0-9 ]*PRIVATE KEY|CERTIFICATE)-----|AuthKey_[A-Z0-9]{10}\.p8",
    "凭据格式": r"(?:gh[pousr]_|github_pat_|xox[bpars]-|sk-|AKIA|ASIA)[\w-]{16,}"
                r"|Bearer\s+[\w./+-]{18,}|://[^/\s:]+:[^/\s]+@|eyJ[\w-]{16,}\.eyJ",
    "疑似凭据赋值": r"""(?:api[_-]?key|password|secret|token|access[_-]?key|issuer[_-]?id|team[_-]?id)["']?\s*[:=]\s*(?:["'][\w./+-]{10,}|[a-z0-9_-]{20,})""",
}
RULES = {name: re.compile(pattern, re.I) for name, pattern in RULES.items()}


def git(*args):
    return subprocess.check_output(["git", *args])


def scan(text, where):
    for name, pattern in RULES.items():
        if pattern.search(text):
            raise SystemExit(f"公开检查未通过（{where}）{name}。请在本地复核，勿粘贴原文。")


@lru_cache(maxsize=1)
def private_blobs():
    # 本机有独立私有检出时，即使把整份文件改名或移到公共目录也能发现。
    if not Path("pro/.git").exists():
        return set()
    env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
    data = subprocess.check_output(["git", "-C", "pro", "ls-tree", "-r", "-z", "HEAD"], env=env)
    return {row.split(b"\t", 1)[0].split()[2] for row in data.split(b"\0") if row}


def changes(args, where):
    # 关闭重命名检测，避免把原文件改名到禁止路径后绕过检查。
    diff = ["diff", "--no-ext-diff", "--no-textconv", "--no-renames",
            "--no-color", "--diff-filter=AMT", *args]
    raw = git(*diff, "--raw", "--no-abbrev", "-z").split(b"\0")
    for meta, name in zip(raw[::2], raw[1::2]):
        path = name.decode()
        _, mode, _, blob, _ = meta.split()
        if BLOCKED.search(path) or mode in (b"160000", b"120000"):
            raise SystemExit(f"公开检查未通过（{where}）包含受限文件、嵌套仓库或链接。")
        if blob in private_blobs() and git("cat-file", "-s", blob).strip() != b"0":
            raise SystemExit(f"公开检查未通过（{where}）文件与本机私有检出内容相同。")
        scan(path, where)
    patch = git(*diff, "-U0").decode("utf-8", "replace")
    for line in patch.split("\n"):
        if line.startswith("+"):
            scan(line[1:], where)


def history(base, head):
    # 逐提交对比第一父提交，同时遍历合入的分支，覆盖中途新增又删除的内容。
    for row in git("rev-list", "--parents", head, "^" + base).decode().splitlines():
        commit, *parents = row.split()
        where = commit[:10]
        scan(git("show", "-s", "--format=%B", commit).decode(), where)
        if not parents:
            raise SystemExit("待推送历史含独立根提交，请核对仓库及基线。")
        changes([parents[0], commit], where)


def pre_push():
    for row in sys.stdin:
        _, new, ref, old = row.split()
        if not new.strip("0"):
            continue
        scan(ref, "远程引用名")
        if git("cat-file", "-t", new).strip() == b"tag":
            scan(git("cat-file", "tag", new).decode(), "标签说明")
        base = old if old.strip("0") else "refs/remotes/origin/main"
        history(base, new + "^{commit}")


def install():
    if subprocess.run(["git", "config", "--get", "core.hooksPath"],
                      stdout=subprocess.DEVNULL).returncode == 0:
        raise SystemExit("已配置自定义钩子目录，请在现有钩子中调用本检查。")
    folder = Path(git("rev-parse", "--git-path", "hooks").decode().strip())
    folder.mkdir(parents=True, exist_ok=True)
    hooks = {}
    for name in ("pre-commit", "commit-msg", "pre-push"):
        path = folder / name
        content = f'#!/bin/sh\nexec python3 scripts/public_check.py {name} "$@"\n'
        if path.is_symlink() or (path.exists() and path.read_text() != content):
            raise SystemExit(f"保留已有 {name}，请手动集成检查。")
        hooks[path] = content
    for path, content in hooks.items():
        path.write_text(content)
        path.chmod(0o755)


if __name__ == "__main__":
    action, *args = sys.argv[1:]
    if action == "install":
        install()
    elif action == "pre-commit":
        changes(["--cached"], "暂存区")
    elif action == "commit-msg":
        scan(Path(args[0]).read_text(), "提交说明")
    elif action == "pre-push":
        pre_push()
    elif action == "range":
        history(*args)
    else:
        raise SystemExit("未知检查方式")
    print("公开仓库检查通过", action)
