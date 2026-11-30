-- The folders the server listed for an account at its last sign-in, so the Accounts page can show
-- "7 von 9" and the mails each folder holds without asking the server.
CREATE TABLE mail_server_folder (
    account TEXT NOT NULL,
    name TEXT NOT NULL,
    label TEXT NOT NULL,
    PRIMARY KEY (account, name)
);
