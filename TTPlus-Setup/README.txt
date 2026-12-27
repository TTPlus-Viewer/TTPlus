TT+ Setup 1.0.0. Code licensed under GPLv3. Place matching manifest.json, release.pub, source.zip and payload.zip in release/. Run Rebuild.ps1 with Windows PowerShell, .NET Framework 4.8 and licensed Visual Studio VC143 runtime files. Run TTPlus-Setup.exe /test for isolated tests.

For an independent offline test build, place the portable client files built from the matching source in portable/ and run Rebuild.ps1 -Preview. This creates a test-only executable that supports /test. No signing material is needed for that test.
