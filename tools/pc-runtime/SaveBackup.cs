using System;
using System.Collections.Generic;
using System.IO;
using System.Security.Cryptography;
using System.Text;

namespace DeadSpaceBootstrap
{
    internal static class SaveBackup
    {
        private static string Hash(byte[] bytes) { using (var hash = SHA256.Create()) return BitConverter.ToString(hash.ComputeHash(bytes)).Replace("-", ""); }
        private static bool IsSaveName(string name)
        { return name == Path.GetFileName(name) && name.IndexOfAny(new[] { '/', '\\', ':' }) < 0 && (name.EndsWith(".sb", StringComparison.OrdinalIgnoreCase) || name == "last_version.txt"); }
        private const string ProfilePrefix = "# IPA profile ";

        internal static string ReadProfile(string manifest)
        {
            SaveStorage.RequireNoLinks(manifest);
            if (!File.Exists(manifest)) return null;
            string recorded = Array.Find(File.ReadAllLines(manifest, Encoding.UTF8),
                line => line.StartsWith(ProfilePrefix, StringComparison.Ordinal));
            return recorded == null ? null : recorded.Substring(ProfilePrefix.Length);
        }

        internal static string Restore(string manifest, string destination, string profile = null)
        {
            SaveStorage.RequireStopped();
            manifest = Path.GetFullPath(manifest); destination = Path.GetFullPath(destination);
            SaveStorage.RequireNoLinks(manifest); SaveStorage.RequireNoLinks(destination);
            if (Path.GetFileName(manifest) != "original.sha256") throw new InvalidDataException("请选择编辑器生成的 original.sha256");
            string source = Path.GetDirectoryName(manifest);
            var requested = new Dictionary<string, byte[]>(StringComparer.OrdinalIgnoreCase);
            string[] lines = File.ReadAllLines(manifest, Encoding.UTF8);
            string recorded = Array.Find(lines, line => line.StartsWith(ProfilePrefix, StringComparison.Ordinal));
            if (profile != null && (recorded == null ? profile != "current" : recorded != ProfilePrefix + profile))
                throw new InvalidDataException("备份与所选 IPA 版本不符。");
            foreach (string line in lines)
            {
                if (line.Length == 0 || line.StartsWith("#")) continue;
                if (line.Length < 67 || line.Substring(64, 2) != "  ") throw new InvalidDataException("备份清单格式异常");
                string name = line.Substring(66);
                if (!IsSaveName(name) || requested.ContainsKey(name)) throw new InvalidDataException("备份文件名异常或重复");
                string path = Path.Combine(source, name); SaveStorage.RequireNoLinks(path);
                byte[] bytes = File.ReadAllBytes(path);
                if (!String.Equals(Hash(bytes), line.Substring(0, 64), StringComparison.OrdinalIgnoreCase)) throw new InvalidDataException("备份校验失败：" + name);
                requested.Add(name, bytes);
            }
            if (requested.Count == 0) throw new InvalidDataException("备份为空");
            return Commit(destination, requested, null, profile, "从备份恢复 " + manifest);
        }

        internal static string WriteEdits(string destination, Dictionary<string, byte[]> requested,
            Dictionary<string, string> expected, string profile, string description)
        {
            if (requested.Count == 0) throw new InvalidDataException("没有实际修改");
            foreach (var file in requested)
            {
                if (!IsSaveName(file.Key) || !expected.ContainsKey(file.Key)) throw new InvalidDataException("编辑文件名异常");
                if (Hash(file.Value) == expected[file.Key]) throw new InvalidDataException("没有实际修改");
                new SaveDocument(Path.Combine(destination, file.Key), file.Value);
            }
            return Commit(destination, requested, expected, profile, description);
        }

        private static string Commit(string destination, Dictionary<string, byte[]> requested,
            Dictionary<string, string> expected, string profile, string description)
        {
            SaveStorage.RequireStopped();
            SaveStorage.RequireNoLinks(destination);
            Directory.CreateDirectory(destination);
            foreach (string name in requested.Keys)
            {
                string target = Path.Combine(destination, name); SaveStorage.RequireNoLinks(target);
                if (Directory.Exists(target)) throw new IOException("恢复目标是目录：" + target);
                if (expected != null && (!File.Exists(target) || Hash(File.ReadAllBytes(target)) != expected[name]))
                    throw new IOException("源存档已变化，请重新读取：" + name);
            }
            // Keep room for native sandbox paths that already include an IPA
            // profile, bundle ID and Documents/var.
            string token = DateTime.UtcNow.ToString("yyyyMMdd-HHmmss") + "-" + Guid.NewGuid().ToString("N").Substring(0, 12);
            string backup = Path.Combine(destination, ".save-editor-backups", token);
            SaveStorage.RequireNoLinks(backup); Directory.CreateDirectory(backup);
            var before = new Dictionary<string, byte[]>(StringComparer.OrdinalIgnoreCase);
            var lines = new List<string> { "# Full save set before change" };
            if (profile != null) lines.Add(ProfilePrefix + profile);
            foreach (string file in Directory.GetFiles(destination))
            {
                string name = Path.GetFileName(file); if (!IsSaveName(name)) continue;
                SaveStorage.RequireNoLinks(file); byte[] bytes = File.ReadAllBytes(file); before.Add(name, bytes);
                string copy = Path.Combine(backup, name); File.WriteAllBytes(copy, bytes);
                if (Hash(File.ReadAllBytes(copy)) != Hash(bytes)) throw new IOException("恢复前备份失败");
                lines.Add(Hash(bytes) + "  " + name);
            }
            if (expected != null)
                foreach (var file in expected)
                {
                    byte[] bytes;
                    if (!before.TryGetValue(file.Key, out bytes) || Hash(bytes) != file.Value)
                        throw new IOException("备份期间源存档变化：" + file.Key);
                }
            File.WriteAllLines(Path.Combine(backup, "original.sha256"), lines.ToArray(), new UTF8Encoding(false));
            File.WriteAllText(Path.Combine(backup, "changes.txt"), description, new UTF8Encoding(false));
            var staged = new Dictionary<string, string>(); var published = new List<string>();
            try
            {
                foreach (var file in requested)
                {
                    string temp = Path.Combine(destination, ".edit-" + token + "-" + staged.Count + ".tmp");
                    using (var stream = new FileStream(temp, FileMode.CreateNew, FileAccess.Write, FileShare.None))
                    {
                        staged.Add(file.Key, temp);
                        stream.Write(file.Value, 0, file.Value.Length);
                    }
                    if (Hash(File.ReadAllBytes(temp)) != Hash(file.Value)) throw new IOException("恢复暂存校验失败");
                }
                SaveStorage.RequireStopped();
                foreach (var file in requested)
                {
                    string target = Path.Combine(destination, file.Key); SaveStorage.RequireNoLinks(target);
                    byte[] previous;
                    bool existed = before.TryGetValue(file.Key, out previous);
                    if (existed ? !File.Exists(target) || Hash(File.ReadAllBytes(target)) != Hash(previous) : File.Exists(target))
                        throw new IOException("恢复期间目标变化：" + file.Key);
                    if (existed) File.Replace(staged[file.Key], target, null); else File.Move(staged[file.Key], target);
                    published.Add(file.Key);
                    if (Hash(File.ReadAllBytes(target)) != Hash(file.Value)) throw new IOException("恢复后校验失败");
                }
                var result = new List<string>();
                foreach (var file in requested) result.Add(Hash(file.Value) + "  " + file.Key);
                File.WriteAllLines(Path.Combine(backup, "result.sha256"), result.ToArray(), new UTF8Encoding(false));
                return backup;
            }
            catch
            {
                // Roll back every published member. The complete recovery set
                // remains on disk even if the filesystem refuses rollback.
                for (int index = published.Count - 1; index >= 0; index--)
                {
                    string name = published[index];
                    string target = Path.Combine(destination, name), temp = Path.Combine(destination, ".undo-" + token + "-" + index + ".tmp");
                    byte[] previous;
                    if (before.TryGetValue(name, out previous))
                    {
                        File.WriteAllBytes(temp, previous); File.Replace(temp, target, null);
                    }
                    else File.Move(target, Path.Combine(backup, "new-during-failed-restore-" + name));
                }
                throw;
            }
            finally { foreach (string path in staged.Values) if (File.Exists(path)) File.Delete(path); }
        }
    }
}
