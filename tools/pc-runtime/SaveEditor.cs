using System;
using System.Collections.Generic;
using System.Drawing;
using System.Globalization;
using System.IO;
using System.Security.Cryptography;
using System.Windows.Forms;

namespace DeadSpaceBootstrap
{
    internal sealed partial class LauncherForm
    {
        private readonly ComboBox editorSlot = new NoWheelComboBox(), editorKind = new NoWheelComboBox(), editorGroup = new NoWheelComboBox();
        private readonly DataGridView saveGrid = new DataGridView();
        private readonly Label editorSummary = new DeadSpaceUi.UiLanguage.LocalizedLabel();
        private readonly Dictionary<string, string> pendingSaveChanges = new Dictionary<string, string>();
        private readonly Dictionary<string, SaveFields> pendingUnlocks = new Dictionary<string, SaveFields>(StringComparer.OrdinalIgnoreCase);
        private readonly Button unlockChapters = new Button();
        private readonly Button unlockWeapons = new Button();
        private SaveDocument editorDocument;
        private string editorImportedDirectory, editorImportedProfile;
        private bool populatingSaveGrid;

        private sealed class SaveFields
        {
            internal readonly SaveDocument Document;
            internal readonly Dictionary<string, string> Changes = new Dictionary<string, string>(StringComparer.Ordinal);
            internal SaveFields(SaveDocument document) { Document = document; }
        }

        private void BuildSaveEditor(Control page)
        {
            Heading(page, "自由字段修改（下）", "先选槽位，再按字段编辑或批量解锁。点击底部「应用」前可预览，写入时会备份整组。", 22);
            foreach (var box in new[] { editorSlot, editorKind, editorGroup }) box.DropDownStyle = ComboBoxStyle.DropDownList;
            editorSlot.Items.AddRange(new[] { "存档 1（00）", "存档 2（01）", "存档 3（02）" });
            editorKind.Items.AddRange(new[] { "检查点", "章节存档", "生存存档", "共享设置 / 内购插件", "共享章节 / 成就" });
            editorSlot.Location = new Point(30, 96); editorSlot.Size = new Size(130, 28);
            editorKind.Location = new Point(170, 96); editorKind.Size = new Size(170, 28);
            page.Controls.Add(editorSlot); page.Controls.Add(editorKind);
            var read = new Button { Text = "读取", Location = new Point(350, 94), Size = new Size(90, 32) };
            read.Click += delegate { ReadEditorSave(); }; page.Controls.Add(read);
            var import = new Button { Text = "从备份创建副本", Location = new Point(450, 94), Size = new Size(170, 32) };
            import.Click += delegate { ImportEditorCopy(); }; page.Controls.Add(import);
            editorSummary.Location = new Point(30, 134); editorSummary.Size = new Size(665, 46);
            editorSummary.Text = "每次只写当前文件；检查点和章节档分别保存。读取后可编辑资源、武器、已有背包格与真实内购字段。";
            page.Controls.Add(editorSummary);
            saveGrid.Location = new Point(30, 188); saveGrid.Size = new Size(680, 232);
            saveGrid.AllowUserToAddRows = false; saveGrid.AllowUserToDeleteRows = false; saveGrid.RowHeadersVisible = false;
            saveGrid.AutoGenerateColumns = false; saveGrid.BackgroundColor = Shell;
            saveGrid.DefaultCellStyle.BackColor = Surface; saveGrid.DefaultCellStyle.ForeColor = Ink;
            saveGrid.DefaultCellStyle.SelectionBackColor = Color.FromArgb(40, 80, 95);
            saveGrid.DefaultCellStyle.SelectionForeColor = Ink;
            saveGrid.Columns.Add(new DataGridViewTextBoxColumn { Name = "field", HeaderText = "字段", Width = 355, ReadOnly = true });
            saveGrid.Columns.Add(new DataGridViewTextBoxColumn { Name = "current", HeaderText = "当前值", Width = 135, ReadOnly = true });
            saveGrid.Columns.Add(new DataGridViewTextBoxColumn { Name = "edited", HeaderText = "修改为", Width = 155 });
            saveGrid.CellEndEdit += delegate(object sender, DataGridViewCellEventArgs e)
            {
                if (populatingSaveGrid || editorDocument == null || e.RowIndex < 0 || e.ColumnIndex != 2) return;
                var row = saveGrid.Rows[e.RowIndex]; string path = (string)row.Tag;
                string value = Convert.ToString(row.Cells[2].Value, CultureInfo.InvariantCulture).Trim();
                if (value.Length == 0 || value == editorDocument.Values[path].Value) pendingSaveChanges.Remove(path);
                else pendingSaveChanges[path] = value;
            };
            page.Controls.Add(saveGrid);
            editorGroup.Items.AddRange(new[] { "资源与升级", "武器", "背包", "内购插件", "章节与周目", "共享设置", "进度（只读）", "全部" });
            editorGroup.Location = new Point(30, 430); editorGroup.Size = new Size(165, 28);
            editorGroup.SelectedIndexChanged += delegate { if (!DeadSpaceUi.UiLanguage.IsApplying) PopulateSaveGrid(); }; page.Controls.Add(editorGroup);
            LabelText(page, "帮助：0/1 为开关；物品类型须在本档中已有。只写当前文件，保存前自动备份并检查源文件未变化；不确定的数值不要修改。", 210, 433, 495, 80);
            var preview = new Button { Text = "预览更改", Location = new Point(30, 526), Size = new Size(140, 32) };
            preview.Click += delegate { PreviewEditorChanges(); }; page.Controls.Add(preview);
            var active = new Button { Text = "返回所选存档位置", Location = new Point(185, 526), Size = new Size(165, 32) };
            active.Click += delegate { ResetEditorLocation(); ReadEditorSave(); }; page.Controls.Add(active);
            var restore = new Button { Text = "恢复整组备份", Location = new Point(365, 526), Size = new Size(155, 32) };
            restore.Click += delegate { RestoreEditorBackup(); }; page.Controls.Add(restore);
            unlockChapters.Text = "解锁所选槽位全部章节";
            unlockChapters.SetBounds(30, 574, 212, 34);
            unlockChapters.Click += delegate { StageUnlock(true); }; page.Controls.Add(unlockChapters);
            unlockWeapons.Text = "解锁所选槽位全部武器";
            unlockWeapons.SetBounds(254, 574, 212, 34);
            unlockWeapons.Click += delegate { StageUnlock(false); }; page.Controls.Add(unlockWeapons);
            editorSlot.SelectedIndexChanged += delegate { InvalidateEditor(); };
            editorKind.SelectedIndexChanged += delegate { editorSlot.Enabled = editorKind.SelectedIndex < 3; InvalidateEditor(); };
            editorSlot.SelectedIndex = 0; editorKind.SelectedIndex = 0; editorGroup.SelectedIndex = 0;
            foreach (Control control in page.Controls)
            {
                if (control is Label && control.Top == 64) control.Height = 44;
                else if (control.Top >= 486) control.Top += 72;
                else if (control.Top >= 94) control.Top += 24;
            }
        }

        private void InvalidateEditor()
        {
            if (DeadSpaceUi.UiLanguage.IsApplying) return;
            saveGrid.CancelEdit();
            editorDocument = null; pendingSaveChanges.Clear(); saveGrid.Rows.Clear();
            editorSummary.Text = "文件或位置已切换，请点击读取。";
        }
        private void ResetEditorLocation()
        {
            editorImportedDirectory = null;
            editorImportedProfile = null;
            pendingUnlocks.Clear();
            loadedSave = null;
            writeSave.Enabled = false;
            attackPlugin.Enabled = defensePlugin.Enabled = lootPlugin.Enabled = false;
            InvalidateEditor();
        }
        private string EditorDirectory()
        {
            if (resourceProfile == null || !resourceProfile.Adapted || String.IsNullOrEmpty(resourceProfile.BundleIdentifier))
                throw new InvalidDataException("请先选择已识别的 IPA。");
            return editorImportedDirectory ?? Path.Combine(
                SaveStorage.ProfilePath(SelectedDataRoot(), resourceProfile.BundleIdentifier), "Documents", "var");
        }
        private string EditorProfile()
        { return editorImportedDirectory == null ? resourceProfile.Id : editorImportedProfile; }
        private string EditorFile()
        {
            string[] kinds = { "CheckpointSave.sb", "LevelSave.sb", "SurvivalSave.sb", "settings.sb", "AchievementsSave.sb" };
            int kind = Math.Max(0, editorKind.SelectedIndex);
            return Path.Combine(EditorDirectory(), kind < 3 ? editorSlot.SelectedIndex.ToString("00", CultureInfo.InvariantCulture) + "_" + kinds[kind] : kinds[kind]);
        }
        private void ReadEditorSave()
        {
            try
            {
                saveGrid.CancelEdit();
                pendingSaveChanges.Clear();
                string file = EditorFile();
                SaveStorage.RequireNoLinks(file);
                editorDocument = new SaveDocument(file);
                SaveFields preset;
                if (pendingUnlocks.TryGetValue(file, out preset))
                {
                    if (preset.Document.Sha256 != editorDocument.Sha256)
                        throw new IOException("已排队的存档发生变化，请撤销后重新读取。");
                    foreach (var field in preset.Changes) pendingSaveChanges[field.Key] = field.Value;
                }
                editorSummary.Text = (editorImportedDirectory == null ? "所选存档位置：" : "实验副本：") + editorDocument.FilePath + "\r\nSHA256 " + editorDocument.Sha256.Substring(0, 16) + "…；仅编辑此文件，读取后保存会检查源文件未变。";
                if (editorKind.SelectedIndex >= 3) editorGroup.SelectedIndex = editorKind.SelectedIndex == 3 ? 3 : 4;
                else if (editorKind.SelectedIndex == 2) editorGroup.SelectedIndex = 7;
                PopulateSaveGrid();
            }
            catch (Exception error) { editorDocument = null; saveGrid.Rows.Clear(); status.Text = "无法读取存档：" + error.Message; }
        }
        private void PopulateSaveGrid()
        {
            if (editorDocument == null) return;
            saveGrid.EndEdit(); populatingSaveGrid = true;
            try
            {
                saveGrid.Rows.Clear();
                // Category identity is independent of the translated caption.
                string[] groups = { "资源与升级", "武器", "背包", "内购插件", "章节与周目", "共享设置", "进度（只读）", "全部" };
                string group = groups[Math.Max(0, editorGroup.SelectedIndex)];
                var paths = new List<string>(editorDocument.Values.Keys); paths.Sort(StringComparer.Ordinal);
                foreach (string path in paths)
                {
                    var field = editorDocument.Values[path]; if (group != "全部" && field.Group != group) continue;
                    string pending; pendingSaveChanges.TryGetValue(path, out pending);
                    int index = saveGrid.Rows.Add(DeadSpaceUi.UiLanguage.TranslateEditorLabel(EditorLabel(field)), field.Value, pending ?? ""); var row = saveGrid.Rows[index]; row.Tag = path;
                    row.Cells[0].ToolTipText = path;
                    row.Cells[2].ReadOnly = !field.Editable;
                    if (!field.Editable) row.Cells[2].Value = DeadSpaceUi.UiLanguage.Translate("只读");
                }
            }
            finally { populatingSaveGrid = false; }
        }
        private string EditorLabel(SaveValue field)
        {
            string path = field.Path;
            var labels = new Dictionary<string, string> { { "hp", "生命值" }, { "credits", "金钱 / 信用点" }, { "nodes", "能量节点" },
                { "upgrade_level_rig", "护甲等级（RIG）" }, { "upgrade_level_health", "生命升级" }, { "upgrade_level_o2", "氧气升级" },
                { "telekinesis_available", "念力可用" }, { "plasmasaw_available", "切割锯可用" }, { "gameCompleted", "通关标志" }, { "plus", "周目标志" },
                { "available", "持有" }, { "clip", "弹匣 / 能量数值" }, { "altmode", "副模式状态" }, { "current", "当前装备" }, { "unlocked", "已解锁" },
                { "complete", "完成标志" }, { "level", "关卡" }, { "difficulty", "难度" }, { "name", "名称" }, { "level_id", "保存关卡" }, { "savetype", "保存类型" },
                { "attack", "攻击增强" }, { "defense", "防御增强" }, { "loot", "资源增强" }, { "nodes_2", "节点增强" }, { "nodes_1_registration", "注册增强" }, { "language", "语言" },
                { "subtitles_enabled", "字幕" }, { "auto_reload", "自动装弹" }, { "tutorials_enabled", "教程提示" }, { "y_flipped", "反转垂直" },
                { "plus_unlocked", "新周目解锁提示" }, { "sfx_volume", "音效音量" }, { "music_volume", "音乐音量" }, { "brightness", "亮度" }, { "sensitivity", "灵敏度" } };
            int last = path.LastIndexOf('/'); string leaf = path.Substring(last + 1), label;
            if (!labels.TryGetValue(leaf, out label)) label = leaf;
            if (path.StartsWith("player/weapons/"))
            {
                string[] parts = path.Split('/');
                var weapons = new Dictionary<string, string> { { "plasmacutter", "等离子切割器" }, { "ripper", "切割锯" }, { "linegun", "线性枪" }, { "corer", "岩石取芯器" }, { "burst_rifle", "大脉冲" }, { "stasis", "静滞" } };
                string weapon; if (!weapons.TryGetValue(parts[2], out weapon)) weapon = parts[2]; return weapon + " · " + label;
            }
            if (path.StartsWith("levelCompletes/") || path.StartsWith("achievementCompletes/"))
            {
                string prefix = path.Substring(0, last); SaveValue title, difficulty;
                if (editorDocument.Values.TryGetValue(prefix + "/level", out title) || editorDocument.Values.TryGetValue(prefix + "/name", out title))
                    return title.Value + (editorDocument.Values.TryGetValue(prefix + "/difficulty", out difficulty) ? " / " + difficulty.Value : "") + " · " + label;
            }
            return last < 0 || path.StartsWith("player/") && last == 6 ? label : path.Substring(0, last) + " · " + label;
        }
        private Dictionary<string, string> EditorChanges()
        {
            if (editorDocument == null) throw new InvalidDataException("请先读取存档");
            saveGrid.EndEdit(); return new Dictionary<string, string>(pendingSaveChanges);
        }
        private void StageUnlock(bool chapters)
        {
            try
            {
                string directory = EditorDirectory();
                if (chapters && EditorProfile() == "world-1.0.1")
                    throw new InvalidDataException("World 1.0.1 使用独立章节测试档。");
                string slot = editorSlot.SelectedIndex.ToString("00", CultureInfo.InvariantCulture);
                string[] files = chapters
                    ? new[] { slot + "_CheckpointSave.sb", slot + "_LevelSave.sb", "AchievementsSave.sb" }
                    : new[] { slot + "_CheckpointSave.sb", slot + "_LevelSave.sb" };
                var batch = new List<SaveFields>();
                foreach (string name in files)
                {
                    string file = Path.Combine(directory, name);
                    SaveStorage.RequireNoLinks(file);
                    if (!File.Exists(file))
                    {
                        if (name.EndsWith("_CheckpointSave.sb", StringComparison.Ordinal))
                            throw new FileNotFoundException("所选槽位没有检查点。", file);
                        continue;
                    }
                    var document = new SaveDocument(file);
                    if (editorDocument != null && editorDocument.FilePath.Equals(file, StringComparison.OrdinalIgnoreCase)
                        && editorDocument.Sha256 != document.Sha256)
                        throw new IOException("存档变化，请重新读取。");
                    var edit = new SaveFields(document);
                    SaveFields staged;
                    if (pendingUnlocks.TryGetValue(file, out staged))
                    {
                        if (staged.Document.Sha256 != document.Sha256) throw new IOException("存档变化，请撤销后重新读取。");
                        foreach (var field in staged.Changes) edit.Changes.Add(field.Key, field.Value);
                    }
                    foreach (var field in document.UnlockFields(chapters)) edit.Changes[field.Key] = field.Value;
                    if (edit.Changes.Count != 0)
                    {
                        document.EditBytes(edit.Changes);
                        batch.Add(edit);
                    }
                }
                saveGrid.EndEdit();
                foreach (SaveFields edit in batch)
                {
                    pendingUnlocks[edit.Document.FilePath] = edit;
                    if (editorDocument != null && editorDocument.FilePath.Equals(edit.Document.FilePath, StringComparison.OrdinalIgnoreCase))
                        foreach (var field in edit.Document.UnlockFields(chapters)) pendingSaveChanges[field.Key] = field.Value;
                }
                PopulateSaveGrid();
                status.Text = batch.Count == 0 ? "所选槽位没有可解锁的字段。" : "解锁已排队。可预览后点击「应用」。";
            }
            catch (Exception error) { status.Text = error.Message; }
        }

        private Dictionary<string, SaveFields> EditorBatch()
        {
            var batch = new Dictionary<string, SaveFields>(pendingUnlocks, StringComparer.OrdinalIgnoreCase);
            if (editorDocument != null)
            {
                var changes = EditorChanges();
                if (changes.Count != 0 || batch.ContainsKey(editorDocument.FilePath))
                {
                    var edit = new SaveFields(editorDocument);
                    foreach (var field in changes) edit.Changes.Add(field.Key, field.Value);
                    batch[editorDocument.FilePath] = edit;
                }
            }
            return batch;
        }
        private void PreviewEditorChanges()
        {
            try
            {
                var previews = new List<string>();
                foreach (var edit in EditorBatch().Values)
                {
                    if (edit.Changes.Count == 0) continue;
                    string summary = edit.Document.Preview(edit.Changes);
                    previews.Add(Path.GetFileName(edit.Document.FilePath) + "\r\n" + summary);
                }
                MessageBox.Show(this, previews.Count == 0 ? "没有待应用的字段修改。" : String.Join("\r\n\r\n", previews.ToArray()),
                    "更改预览", MessageBoxButtons.OK, MessageBoxIcon.Information);
            }
            catch (Exception error) { status.Text = "更改未通过检查：" + error.Message; }
        }
        private void WriteEditorChanges()
        {
            ApplyAllSaveChanges();
        }
        private void ApplyAllSaveChanges()
        {
            try
            {
                SaveStorage.RequireStopped();
                bool attack = attackPlugin.Checked, defense = defensePlugin.Checked, loot = lootPlugin.Checked;
                bool pluginChanges = loadedSave != null && (loadedSave.NeedsInitialization ||
                    attack != loadedSave.Enabled("attack") || defense != loadedSave.Enabled("defense") || loot != loadedSave.Enabled("loot"));
                string directory = EditorDirectory();
                var files = new Dictionary<string, byte[]>(StringComparer.OrdinalIgnoreCase);
                var originals = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
                var descriptions = new List<string>();
                foreach (var edit in EditorBatch().Values)
                {
                    if (edit.Changes.Count == 0) continue;
                    string file = edit.Document.FilePath;
                    if (!Path.GetDirectoryName(file).Equals(directory, StringComparison.OrdinalIgnoreCase))
                        throw new IOException("存档位置已切换，请重新读取。");
                    string name = Path.GetFileName(file);
                    originals.Add(name, edit.Document.Sha256);
                    files.Add(name, edit.Document.EditBytes(edit.Changes));
                    descriptions.Add(name + "\r\n" + edit.Document.Preview(edit.Changes));
                }
                if (pluginChanges)
                {
                    if (!Path.GetDirectoryName(loadedSave.FilePath).Equals(directory, StringComparison.OrdinalIgnoreCase))
                        throw new IOException("共享设置位置已切换，请重新读取。");
                    loadedSave.RequireUnchanged();
                    const string name = "settings.sb";
                    byte[] edited;
                    if (files.TryGetValue(name, out edited))
                    {
                        if (originals[name] != loadedSave.Sha256) throw new IOException("共享设置已变化，请重新读取。");
                        files[name] = new SaveSettings(loadedSave.FilePath, edited).EditBytes(attack, defense, loot);
                    }
                    else
                    {
                        originals.Add(name, loadedSave.Sha256);
                        files.Add(name, loadedSave.EditBytes(attack, defense, loot));
                    }
                    descriptions.Add(name + " · attack=" + attack + ", defense=" + defense + ", loot=" + loot);
                }
                foreach (string name in new List<string>(files.Keys))
                {
                    if (new SaveDocument(Path.Combine(directory, name), files[name]).Sha256 != originals[name]) continue;
                    files.Remove(name);
                    originals.Remove(name);
                }
                string backup = SaveBackup.WriteEdits(directory, files, originals, EditorProfile(), String.Join("\r\n\r\n", descriptions.ToArray()));
                pendingUnlocks.Clear();
                if (editorDocument != null) ReadEditorSave();
                if (loadedSave != null) ReadCurrentSave();
                status.Text = "已应用并校验 " + files.Count + " 个文件。";
                saveStatus.Text = "已应用全部存档修改并重读。自动备份：\r\n" + backup;
            }
            catch (Exception error)
            {
                status.Text = "未应用存档修改：" + error.Message;
                saveStatus.Text = error.Message;
            }
        }
        private void ImportEditorCopy()
        {
            using (var dialog = new OpenFileDialog { Filter = "存档文件 (*.sb)|*.sb", Title = "选择备份中的任一存档；将复制整组，不改原备份" })
            {
                if (dialog.ShowDialog(this) != DialogResult.OK) return;
                try
                {
                    SaveStorage.RequireStopped();
                    string source = Path.GetDirectoryName(dialog.FileName); SaveStorage.RequireNoLinks(source);
                    string profile = SaveBackup.ReadProfile(Path.Combine(source, "original.sha256")) ?? "unverified";
                    EditorDirectory();
                    string target = Path.Combine(SelectedDataRoot(), "editor-imports", Guid.NewGuid().ToString("N"), "var");
                    SaveStorage.RequireNoLinks(target); Directory.CreateDirectory(target);
                    foreach (string file in Directory.GetFiles(source))
                    {
                        string name = Path.GetFileName(file);
                        if (!name.EndsWith(".sb", StringComparison.OrdinalIgnoreCase) && name != "last_version.txt") continue;
                        SaveStorage.RequireNoLinks(file);
                        byte[] bytes = File.ReadAllBytes(file); string destination = Path.Combine(target, name);
                        File.WriteAllBytes(destination, bytes);
                        using (var hash = SHA256.Create())
                        {
                            string expected = Convert.ToBase64String(hash.ComputeHash(bytes));
                            if (Convert.ToBase64String(hash.ComputeHash(File.ReadAllBytes(destination))) != expected || Convert.ToBase64String(hash.ComputeHash(File.ReadAllBytes(file))) != expected)
                                throw new IOException("备份副本校验失败：" + name);
                        }
                    }
                    ResetEditorLocation(); editorImportedDirectory = target; editorImportedProfile = profile; ReadEditorSave();
                    status.Text = "正在编辑导入副本；原备份和活动存档均保留。副本不会自动用于游戏。";
                }
                catch (Exception error) { status.Text = "未导入：" + error.Message; }
            }
        }
        private void RestoreEditorBackup()
        {
            using (var dialog = new OpenFileDialog { Filter = "编辑器备份清单|original.sha256", Title = "选择需要恢复的整组备份" })
            {
                if (dialog.ShowDialog(this) != DialogResult.OK) return;
                try
                {
                    string destination = EditorDirectory();
                    if (MessageBox.Show(this, "将把备份清单中的全部文件恢复到：\r\n" + destination + "\r\n\r\n会先完整备份当前存档；未列出的文件保留。", "恢复整组存档", MessageBoxButtons.OKCancel, MessageBoxIcon.Question) != DialogResult.OK) return;
                    string backup = SaveBackup.Restore(dialog.FileName, destination, EditorProfile());
                    pendingUnlocks.Clear(); InvalidateEditor(); ReadEditorSave();
                    if (loadedSave != null) ReadCurrentSave();
                    status.Text = "已恢复并校验；恢复前备份：" + backup;
                }
                catch (Exception error) { status.Text = "恢复失败：" + error.Message; }
            }
        }
    }
}

