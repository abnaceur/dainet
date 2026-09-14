"""Bounded loopback TCP links for controlled consensus partition tests.
Opaque engine traffic only; no host firewall, route or installed service changes.
"""
import select
import socket
import threading


class Links:
    def __init__(self, destinations):
        self.lock = threading.Lock()
        self.partition = None
        self.stopped = threading.Event()
        self.connections = {}
        self.servers = {}
        self.threads = []
        self.destinations = destinations
        self.slots = threading.BoundedSemaphore(80)
        for source in range(len(destinations)):
            for target in range(len(destinations)):
                if source == target:
                    continue
                server = socket.socket()
                server.bind(("127.0.0.1", 0))
                server.listen(4)
                server.settimeout(0.2)
                self.servers[source, target] = server
                thread = threading.Thread(target=self.accept, args=(source, target, server), daemon=True)
                thread.start()
                self.threads.append(thread)

    def port(self, source, target):
        return self.servers[source, target].getsockname()[1]

    def allowed(self, source, target):
        return self.partition is None or ((source in self.partition) == (target in self.partition))

    def accept(self, source, target, server):
        while not self.stopped.is_set():
            try:
                client, _ = server.accept()
            except socket.timeout:
                continue
            except OSError:
                break
            with self.lock:
                permit = self.allowed(source, target)
            if not permit or not self.slots.acquire(blocking=False):
                client.close()
                continue
            thread = threading.Thread(target=self.forward, args=(source, target, client), daemon=True)
            thread.start()

    def forward(self, source, target, client):
        remote = None
        try:
            remote = socket.create_connection(("127.0.0.1", self.destinations[target]), timeout=1)
            client.settimeout(1)
            remote.settimeout(1)
            with self.lock:
                if not self.allowed(source, target) or self.stopped.is_set():
                    return
                self.connections[client] = (remote, source, target)
            while not self.stopped.is_set():
                ready, _, _ = select.select([client, remote], [], [], 0.2)
                for stream in ready:
                    data = stream.recv(65536)
                    if not data:
                        return
                    (remote if stream is client else client).sendall(data)
        except (OSError, ValueError):
            pass
        finally:
            with self.lock:
                self.connections.pop(client, None)
            client.close()
            if remote:
                remote.close()
            self.slots.release()

    def cut(self, first_group):
        with self.lock:
            self.partition = set(first_group)
            for client, (remote, source, target) in list(self.connections.items()):
                if not self.allowed(source, target):
                    for stream in (client, remote):
                        try:
                            stream.shutdown(socket.SHUT_RDWR)
                        except OSError:
                            pass
                        stream.close()

    def heal(self):
        with self.lock:
            self.partition = None

    def close(self):
        self.stopped.set()
        for server in self.servers.values():
            server.close()
        with self.lock:
            for client, (remote, _, _) in list(self.connections.items()):
                client.close()
                remote.close()
        for thread in self.threads:
            thread.join(timeout=1)
