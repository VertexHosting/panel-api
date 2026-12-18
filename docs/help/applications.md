# Configure a primary application

Pick the app you use most. Its console appears on Overview and Files starts in its working directory.

## Choose an existing app

1. Open your instance and choose **Applications**.
2. If there's just one app, vPanel uses it automatically. Otherwise, select the app by name. Turn on [Advanced features](/help/access) to check its working directory.
3. Choose **Set as primary** and return to **Overview**. A star marks the primary app.

Changing the primary selection leaves running processes alone. You can still select any other app under Applications.

## Add a process

Choose **Add application**. If a launch command normally looks like `/srv/api/bin/api --port 8080`, split it into these fields.

- **Executable** is `/srv/api/bin/api`.
- **Arguments** has two lines. Put `--port` on the first and `8080` on the second.
- **Working directory** is `/srv/api` if that’s where the app expects its configuration files.

The executable and directory must already exist inside the guest. Set the user, group and environment as required by the app. Save it, start it and [watch the console](/help/console) for the actual listening port.

## If it exits immediately

Check the executable path, then check whether the selected user can read the configuration and run the executable. A relative filename such as `config.json` is resolved from the working directory. Look under [Files](/help/files) in the same scope.

> **Sharing access** to app configuration can expose environment values. Check the permissions you grant before inviting someone.
