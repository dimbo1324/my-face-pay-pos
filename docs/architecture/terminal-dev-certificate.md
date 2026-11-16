# Terminal Development Certificate (debug builds only)

The gateway requires a client certificate (mTLS). A real terminal receives its identity at
provisioning; during development the debug build of the Android app imports a certificate
that the developer pushes with `adb`. The importer (`DevCertificateImporter`) exists only
in the `debug` source set; a release build contains an empty `DevStartup` and no importer.

## Steps

1. Produce the terminal certificate archive with the project PKI task (it writes a PKCS#12
   file and its password file):

   ```text
   cargo xtask pki terminal <terminal-id>
   ```

   The archive must use algorithms Android's PKCS#12 reader understands (RSA or ECDSA key,
   standard PBE). If the import log says the keystore could not be loaded, re-export the
   archive with legacy encryption.

2. Install the debug build, then put both files into the app's private `files/` directory.
   `adb push` cannot write there, so stage them in `/data/local/tmp` and copy with
   `run-as` (which works for debug builds only):

   ```text
   adb push dev-terminal.p12 /data/local/tmp/dev-terminal.p12
   adb push dev-terminal.p12.password /data/local/tmp/dev-terminal.p12.password
   adb shell run-as com.company.pos cp /data/local/tmp/dev-terminal.p12 files/dev-terminal.p12
   adb shell run-as com.company.pos cp /data/local/tmp/dev-terminal.p12.password files/dev-terminal.p12.password
   adb shell rm /data/local/tmp/dev-terminal.p12 /data/local/tmp/dev-terminal.p12.password
   ```

3. Restart the app (`adb shell am force-stop com.company.pos`, then launch it). On start
   the importer reads `files/dev-terminal.p12` with the password from
   `files/dev-terminal.p12.password`, installs the key and certificate chain into the
   AndroidKeyStore under the alias `facepay-terminal`, and deletes both files after a
   successful import.

4. Check the result with `cargo xtask android-logs`: look for
   `dev terminal certificate imported into the keystore`. A failure is logged with the
   exception type and message only; the password and key material are never logged. On
   failure the files stay in place so the cause can be fixed and the app restarted.

## Notes

- The gateway accepts only certificates signed by the terminal CA (`out/pki/terminal-ca.crt`,
  its `tls.client_ca_file`). A terminal certificate issued before the CA split must be re-issued
  with `pki terminal <id> --force`, imported again, and its new fingerprint registered in
  `terminals.certificate_fingerprint`. The app trusts `ca.crt` for the gateway's own certificate only because the build is given it (`out/pki/ca.crt` by default in a debug build, `-PgatewayCaFile` otherwise; see `pki.md`).

- Delete the two files from `/data/local/tmp` as in step 2; they hold the terminal's key.
- Import again with new files whenever the certificate is reissued: the alias is replaced.
- The same keystore entry is used by the HTTP client for every call to the gateway; the
  client does not select an alias, it offers the single terminal identity it finds.
- Uninstalling the app removes the keystore entry.
