namespace DeadSpaceUi
{
    internal static class ProductIdentity
    {
#if R09_PRIVATE_CANDIDATE
        internal const string DirectoryName = "DeadSpaceMobile-R0.9";
        internal const string RegistryProduct = @"Software\DeadSpaceMobile\R09";
        internal const string RegistryUninstall = @"Software\Microsoft\Windows\CurrentVersion\Uninstall\DeadSpaceMobileR09";
        internal const string Shortcut = "DEAD SPACE MOBILE R0.9.lnk";
        internal const string DisplayName = "DEAD SPACE MOBILE R0.9";
        internal const string Version = "r0.9";
#else
        internal const string DirectoryName = "DeadSpaceLegacy";
        internal const string RegistryProduct = @"Software\DeadSpaceLegacy\R15";
        internal const string RegistryUninstall = @"Software\Microsoft\Windows\CurrentVersion\Uninstall\DeadSpaceLegacyR15";
        internal const string Shortcut = "DEAD SPACE MOBILE.lnk";
        internal const string DisplayName = "DEAD SPACE MOBILE R2";
        internal const string Version = "R15-unknown";
#endif
    }
}
