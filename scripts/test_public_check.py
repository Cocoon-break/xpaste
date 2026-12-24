"""使用临时仓库测试钩子，不接触当前工作区的暂存文件。"""
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path


class PublicCheck(unittest.TestCase):
    def run_in_repo(self, *args, passed=True, stdin=None):
        env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
        result = subprocess.run(args, cwd=self.root, capture_output=True, text=True,
                                input=stdin, env=env)
        self.assertEqual(result.returncode == 0, passed, result.stderr)
        return result.stdout + result.stderr

    def git(self, *args, **kw):
        return self.run_in_repo("git", *args, **kw)

    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.git("init", "-q", "-b", "main")
        self.git("config", "user.name", "Developer")
        self.git("config", "user.email", "dev@example.com")
        self.git("config", "commit.gpgSign", "false")
        (self.root / "scripts").mkdir()
        shutil.copy(Path(__file__).with_name("public_check.py"), self.root / "scripts")
        self.checker = (sys.executable, "scripts/public_check.py")
        self.git("add", "scripts")
        self.git("commit", "-qm", "初始提交")
        self.git("update-ref", "refs/remotes/origin/main", "HEAD")

    def stage(self, path, text):
        file = self.root / path
        file.parent.mkdir(exist_ok=True, parents=True)
        file.write_text(text)
        self.git("add", path)

    def test_hooks(self):
        self.run_in_repo(*self.checker, "install")
        self.run_in_repo(*self.checker, "install")
        self.stage("guide.md", "使用说明")
        self.git("commit", "-qm", "补充说明")
        self.stage("guide.md", "hello")
        self.git("commit", "-qm", "M" + "33", passed=False)
        self.stage("pro/internal.md", "test")
        self.git("commit", "-qm", "变更", passed=False)

    def test_only_staged(self):
        self.stage("guide.md", "public")
        text = "sk-" + "x" * 30
        (self.root / "guide.md").write_text(text)
        self.run_in_repo(*self.checker, "pre-commit")
        self.git("add", "guide.md")
        (self.root / "guide.md").write_text("public")
        out = self.run_in_repo(*self.checker, "pre-commit", passed=False)
        self.assertNotIn(text, out)

    def test_deleted_in_later_commit(self):
        self.stage("doc.md", "M" + "33")
        self.git("commit", "-qm", "中间提交")
        self.git("rm", "-q", "doc.md")
        self.git("commit", "-qm", "移除")
        sha = self.git("rev-parse", "HEAD").strip()
        row = f"refs/heads/topic {sha} refs/heads/topic {'0'*40}\n"
        self.run_in_repo(*self.checker, "pre-push", stdin=row, passed=False)
        self.run_in_repo(*self.checker, "range", "origin/main", "HEAD", passed=False)

    def test_renamed_copy_from_separate_repo(self):
        self.git("init", "-q", "pro")
        (self.root / "pro" / "example").write_text("synthetic example")
        self.git("-C", "pro", "add", "example")
        self.git("-C", "pro", "-c", "user.name=Test", "-c", "user.email=t@example.com",
                 "-c", "commit.gpgSign=false", "commit", "-qm", "sample")
        self.stage("other.md", "synthetic example")
        self.run_in_repo(*self.checker, "pre-commit", passed=False)

    def test_paths_and_content(self):
        for path in ["test.P12", "docs/mas/test.md", "local/.env.dev", "sign.local"]:
            self.stage(path, "mock")
            self.run_in_repo(*self.checker, "pre-commit", passed=False)
            self.git("restore", "--staged", path)
        for value in ["/" + "Users/example/dev", "password=" + "a"*21, "M" + "34"]:
            self.stage("readme.md", value)
            self.run_in_repo(*self.checker, "pre-commit", passed=False)


if __name__ == "__main__":
    unittest.main()
