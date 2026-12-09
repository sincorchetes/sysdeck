/*
 * A PAM module for the tests of sysdeck-pam, and for nothing else. The tests compile it with `cc`
 * and name it in a folder of services of their own, so the real libpam runs it. It does what the
 * stock modules cannot do without root: it asks for a password and checks it, says things, asks
 * a visible question, and writes down every call (and the cleanup of the handle, with the status
 * that pam_end gave it) in the file named by `log=`.
 *
 * Arguments, all `key=value`:
 *   log=PATH          where to write down what was called
 *   password=TEXT     ask for a password and accept this one
 *   code=TEXT         ask a visible question and accept this answer
 *   info=N error=N    say N messages of each kind before asking
 *   user=NAME         refuse any other user, before asking anything
 *   account=KIND      `expired` or `new_authtok`: what the check of the account answers
 *   fail_setcred=N    make `pam_setcred` fail when its flags include the bit N
 *   putenv=N=V        at `open_session`, add N=V to the environment of PAM (as a module would)
 *
 * At `open_session` it also writes down the terminal (`tty X`) and every variable of the
 * environment of PAM (`env N=V`), as a module such as pam_systemd would read them.
 *
 * It is not a model of how to write a module. It is insecure on purpose.
 */
#define PAM_SM_AUTH
#define PAM_SM_ACCOUNT
#define PAM_SM_SESSION
#include <security/pam_modules.h>
#include <security/pam_ext.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static const char *arg(int argc, const char **argv, const char *key) {
    size_t length = strlen(key);
    for (int i = 0; i < argc; i++) {
        if (strncmp(argv[i], key, length) == 0 && argv[i][length] == '=') {
            return argv[i] + length + 1;
        }
    }
    return NULL;
}

static void note(const char *path, const char *format, ...) {
    if (path == NULL) {
        return;
    }
    FILE *file = fopen(path, "a");
    if (file == NULL) {
        return;
    }
    va_list args;
    va_start(args, format);
    vfprintf(file, format, args);
    va_end(args);
    fputc('\n', file);
    fclose(file);
}

/* Runs in pam_end, with the status that pam_end was given. */
static void cleanup(pam_handle_t *pamh, void *data, int status) {
    (void)pamh;
    note((const char *)data, "cleanup %d", status);
    free(data);
}

/* The first entry point that runs asks for the cleanup, so that pam_end is seen. */
static void watch(pam_handle_t *pamh, const char *log) {
    const void *seen;
    if (log == NULL || pam_get_data(pamh, "sysdeck_test", &seen) == PAM_SUCCESS) {
        return;
    }
    char *copy = strdup(log);
    if (copy != NULL && pam_set_data(pamh, "sysdeck_test", copy, cleanup) != PAM_SUCCESS) {
        free(copy);
    }
}

/* Asks, and says whether the answer is `expected`. A failure of the conversation is its code. */
static int ask(pam_handle_t *pamh, int style, const char *prompt, const char *expected, int *ok) {
    char *answer = NULL;
    int result = pam_prompt(pamh, style, &answer, "%s", prompt);
    if (result != PAM_SUCCESS) {
        return result;
    }
    *ok = answer != NULL && strcmp(answer, expected) == 0;
    if (answer != NULL) {
        explicit_bzero(answer, strlen(answer));
        free(answer);
    }
    return PAM_SUCCESS;
}

PAM_EXTERN int pam_sm_authenticate(pam_handle_t *pamh, int flags, int argc, const char **argv) {
    (void)flags;
    const char *log = arg(argc, argv, "log");
    watch(pamh, log);
    note(log, "authenticate");

    const char *only = arg(argc, argv, "user");
    if (only != NULL) {
        const char *user = NULL;
        if (pam_get_user(pamh, &user, NULL) != PAM_SUCCESS || user == NULL || strcmp(user, only) != 0) {
            return PAM_USER_UNKNOWN;
        }
    }
    const char *infos = arg(argc, argv, "info");
    for (int i = 0; infos != NULL && i < atoi(infos); i++) {
        pam_info(pamh, "info %d", i);
    }
    const char *errors = arg(argc, argv, "error");
    for (int i = 0; errors != NULL && i < atoi(errors); i++) {
        pam_error(pamh, "error %d", i);
    }
    int ok = 1;
    const char *code = arg(argc, argv, "code");
    if (code != NULL) {
        int result = ask(pamh, PAM_PROMPT_ECHO_ON, "Code: ", code, &ok);
        if (result != PAM_SUCCESS) {
            return result;
        }
    }
    const char *password = arg(argc, argv, "password");
    if (password != NULL && ok) {
        int result = ask(pamh, PAM_PROMPT_ECHO_OFF, "Password: ", password, &ok);
        if (result != PAM_SUCCESS) {
            return result;
        }
    }
    return ok ? PAM_SUCCESS : PAM_AUTH_ERR;
}

PAM_EXTERN int pam_sm_setcred(pam_handle_t *pamh, int flags, int argc, const char **argv) {
    const char *log = arg(argc, argv, "log");
    watch(pamh, log);
    note(log, "setcred %d", flags);
    const char *fail = arg(argc, argv, "fail_setcred");
    if (fail != NULL && (flags & atoi(fail)) != 0) {
        return PAM_CRED_ERR;
    }
    return PAM_SUCCESS;
}

PAM_EXTERN int pam_sm_acct_mgmt(pam_handle_t *pamh, int flags, int argc, const char **argv) {
    (void)flags;
    const char *log = arg(argc, argv, "log");
    watch(pamh, log);
    note(log, "acct_mgmt");
    const char *account = arg(argc, argv, "account");
    if (account != NULL && strcmp(account, "expired") == 0) {
        return PAM_ACCT_EXPIRED;
    }
    if (account != NULL && strcmp(account, "new_authtok") == 0) {
        return PAM_NEW_AUTHTOK_REQD;
    }
    return PAM_SUCCESS;
}

PAM_EXTERN int pam_sm_open_session(pam_handle_t *pamh, int flags, int argc, const char **argv) {
    (void)flags;
    const char *log = arg(argc, argv, "log");
    watch(pamh, log);
    note(log, "open_session");

    const char *added = arg(argc, argv, "putenv");
    if (added != NULL) {
        pam_putenv(pamh, added);
    }
    const void *tty = NULL;
    if (pam_get_item(pamh, PAM_TTY, &tty) == PAM_SUCCESS && tty != NULL) {
        note(log, "tty %s", (const char *)tty);
    }
    /* What a module such as pam_systemd would read from the environment of PAM. */
    char **list = pam_getenvlist(pamh);
    for (int i = 0; list != NULL && list[i] != NULL; i++) {
        note(log, "env %s", list[i]);
        free(list[i]);
    }
    free(list);
    return PAM_SUCCESS;
}

PAM_EXTERN int pam_sm_close_session(pam_handle_t *pamh, int flags, int argc, const char **argv) {
    (void)flags;
    const char *log = arg(argc, argv, "log");
    watch(pamh, log);
    note(log, "close_session");
    return PAM_SUCCESS;
}
