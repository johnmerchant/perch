import os, socket, sys

daemon, home = sys.argv[1:]
key_read, key_write = os.pipe()
os.write(key_write, bytes(range(56)))
os.close(key_write)
address = os.path.join(home, "environment.sock")
os.environ["PAM_KWALLET5_LOGIN"] = address
listener = socket.socket(socket.AF_UNIX)
listener.bind(address)
listener.listen()
if os.fork() == 0:
    sender = socket.socket(socket.AF_UNIX)
    sender.connect(address)
    sender.sendall("".join(f"{k}={v}\n" for k, v in os.environ.items() if "\n" not in v).encode())
    os._exit(0)
os.set_inheritable(key_read, True)
os.set_inheritable(listener.fileno(), True)
os.execvp(daemon, [daemon, "--pam-login", str(key_read), str(listener.fileno())])
