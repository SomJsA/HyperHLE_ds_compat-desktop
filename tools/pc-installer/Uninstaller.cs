using System;
using System.Diagnostics;
using System.IO;
using System.Text;
using System.Windows.Forms;
using Microsoft.Win32;

namespace DeadSpaceUninstaller
{
    internal static class UninstallerProgram
    {
        private const string ProductKey = DeadSpaceUi.ProductIdentity.RegistryProduct;
        private const string UninstallKey = DeadSpaceUi.ProductIdentity.RegistryUninstall;

        [STAThread]
        private static int Main(string[] args)
        {
            Application.EnableVisualStyles();
            try
            {
                if (args.Length >= 2 && args[0] == "--cleanup")
                    return Cleanup(args[1]);
                string programRoot = FindProgramRoot();
                DialogResult answer = MessageBox.Show(
                    "将移除程序文件、桌面与开始菜单快捷方式和卸载登记。\n\n" +
                    "GameData、Documents 配置和三槽存档不会删除。",
                    "卸载 DEAD SPACE MOBILE",
                    MessageBoxButtons.OKCancel,
                    MessageBoxIcon.Question);
                if (answer != DialogResult.OK)
                    return 0;
                RemoveLinksAndRegistry(programRoot);
                ScheduleCleanup(programRoot);
                return 0;
            }
            catch (Exception error)
            {
                MessageBox.Show(error.Message, "卸载失败",
                    MessageBoxButtons.OK, MessageBoxIcon.Error);
                return 1;
            }
        }

        private static string FindProgramRoot()
        {
            string executable = Path.GetFullPath(
                System.Reflection.Assembly.GetExecutingAssembly().Location);
            string root = Path.GetDirectoryName(executable);
            if (File.Exists(Path.Combine(root, "installer.json")) ||
                File.Exists(Path.Combine(root, "DeadSpace Launcher.exe")))
                return root;
            using (RegistryKey key = Registry.CurrentUser.OpenSubKey(ProductKey))
            {
                if (key != null)
                {
                    string selected = Convert.ToString(
                        key.GetValue("ProgramRoot"));
                    if (!String.IsNullOrWhiteSpace(selected))
                        return Path.GetFullPath(selected);
                }
            }
            throw new InvalidOperationException("无法确定程序安装目录。");
        }

        private static void RemoveLinksAndRegistry(string programRoot)
        {
            foreach (var folder in new[] { Environment.SpecialFolder.Programs, Environment.SpecialFolder.DesktopDirectory })
            foreach (string shortcut in Directory.GetFiles(Environment.GetFolderPath(folder), "*.lnk"))
            {
                // Do not remove another installation's same-named shortcut.
                if (!File.Exists(shortcut)) continue;
                Type shellType = Type.GetTypeFromProgID("WScript.Shell");
                object shell = Activator.CreateInstance(shellType);
                object link = shellType.InvokeMember("CreateShortcut", System.Reflection.BindingFlags.InvokeMethod, null, shell, new object[] { shortcut });
                string target = Convert.ToString(link.GetType().InvokeMember("TargetPath", System.Reflection.BindingFlags.GetProperty, null, link, null));
                if (String.Equals(Path.GetFullPath(target), Path.Combine(programRoot, "DeadSpace Launcher.exe"), StringComparison.OrdinalIgnoreCase)) File.Delete(shortcut);
            }
            Registry.CurrentUser.DeleteSubKeyTree(ProductKey, false);
            Registry.CurrentUser.DeleteSubKeyTree(UninstallKey, false);
        }

        private static void ScheduleCleanup(string programRoot)
        {
            string executable = Path.GetFullPath(
                System.Reflection.Assembly.GetExecutingAssembly().Location);
            string temporary = Path.Combine(
                Path.GetTempPath(),
                "DeadSpaceLegacy-cleanup-" +
                    Guid.NewGuid().ToString("N") + ".exe");
            File.Copy(executable, temporary, false);
            Process.Start(new ProcessStartInfo
            {
                FileName = temporary,
                Arguments = "--cleanup " + Quote(programRoot),
                UseShellExecute = true,
                Verb = "runas",
                WindowStyle = ProcessWindowStyle.Hidden
            });
        }

        private static int Cleanup(string programRoot)
        {
            programRoot = Path.GetFullPath(programRoot);
#if R09_PRIVATE_CANDIDATE
            RemoveCandidateProgram(programRoot);
            return 0;
#else
            string executable = Path.Combine(
                programRoot, "DeadSpace-Uninstall.exe");
            for (int attempt = 0; attempt < 60; attempt++)
            {
                try
                {
                    if (File.Exists(executable))
                        File.Delete(executable);
                    if (!File.Exists(executable))
                        break;
                }
                catch (IOException) { }
                System.Threading.Thread.Sleep(250);
            }
            for (int attempt = 0; attempt < 80; attempt++)
            {
                try
                {
                    ClearReadOnlyAttributes(programRoot);
                    if (Directory.Exists(programRoot))
                        Directory.Delete(programRoot, true);
                    return 0;
                }
                catch (IOException) { }
                catch (UnauthorizedAccessException) { }
                System.Threading.Thread.Sleep(250);
            }
            string log = Path.Combine(
                Path.GetTempPath(), "DeadSpaceLegacy-uninstall-error.txt");
            File.WriteAllText(log,
                "Unable to remove program directory: " + programRoot,
                new UTF8Encoding(false));
            return 1;
#endif
        }

#if R09_PRIVATE_CANDIDATE
        private static void RemoveCandidateProgram(string programRoot)
        {
            string inventory = Path.Combine(programRoot, "r09-program-files.txt");
            string prefix = programRoot.TrimEnd(Path.DirectorySeparatorChar) + Path.DirectorySeparatorChar;
            var targets = new System.Collections.Generic.List<string>();
            foreach (string entry in File.ReadAllLines(inventory))
            {
                string target = Path.GetFullPath(Path.Combine(programRoot, entry));
                if (String.IsNullOrWhiteSpace(entry) || Path.IsPathRooted(entry) ||
                    Array.IndexOf(entry.Split('/'), "..") >= 0 || !target.StartsWith(prefix, StringComparison.OrdinalIgnoreCase) ||
                    target.StartsWith(Path.Combine(prefix, "UserData") + Path.DirectorySeparatorChar, StringComparison.OrdinalIgnoreCase) ||
                    target.EndsWith(".ipa", StringComparison.OrdinalIgnoreCase) || target.EndsWith(".marker", StringComparison.OrdinalIgnoreCase) ||
                    target.EndsWith(".sb", StringComparison.OrdinalIgnoreCase))
                    throw new InvalidOperationException("Unexpected R0.9 program inventory entry.");
                for (var directory = new DirectoryInfo(Path.GetDirectoryName(target)); directory != null; directory = directory.Parent)
                    if (directory.Exists && (directory.Attributes & FileAttributes.ReparsePoint) != 0)
                        throw new InvalidOperationException("R0.9 program directory contains a link.");
                if (File.Exists(target) && (File.GetAttributes(target) & FileAttributes.ReparsePoint) != 0)
                    throw new InvalidOperationException("R0.9 program inventory contains a link.");
                targets.Add(target);
            }
            foreach (string name in new[] { "installer.json", "DeadSpace-Uninstall.exe" })
                targets.Add(Path.Combine(programRoot, name));
            foreach (string path in targets)
                if (File.Exists(path)) File.Delete(path);
            File.Delete(inventory);
        }
#endif

        private static void ClearReadOnlyAttributes(string root)
        {
            if (!Directory.Exists(root)) return;
            foreach (string file in Directory.EnumerateFiles(root, "*", SearchOption.AllDirectories))
            {
                try { File.SetAttributes(file, FileAttributes.Normal); } catch (Exception) { }
            }
            foreach (string directory in Directory.EnumerateDirectories(root, "*", SearchOption.AllDirectories))
            {
                try { File.SetAttributes(directory, FileAttributes.Directory); } catch (Exception) { }
            }
            try { File.SetAttributes(root, FileAttributes.Directory); } catch (Exception) { }
        }

        private static string Quote(string value)
        {
            return "\"" + value.Replace("\"", "\\\"") + "\"";
        }
    }
}
