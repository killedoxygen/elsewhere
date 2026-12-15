interface Place {
  name: string;
  hint: string;
  parts: ReadonlyArray<readonly [text: string, label?: string]>;
}

export const places: readonly Place[] = [
  {
    name: 'SFTP',
    parts: [['studio', 'SSH alias'], [':'], ['~/sites/Atlas', 'Remote folder']],
    hint: 'Connect with the same SSH keys and jump hosts you use in your terminal',
  },
  {
    name: 'S3',
    parts: [['s3://', 'Protocol'], ['key', 'Access key ID'], ['@'], ['atlas', 'Bucket'], ['/art', 'Folder']],
    hint: 'For Amazon S3 and compatible services, enter your secret key separately',
  },
  {
    name: 'WebDAV',
    parts: [['webdavs://', 'HTTPS'], ['studio', 'Server'], ['/files', 'Folder']],
    hint: 'Open a shared folder over HTTPS using its WebDAV address',
  },
  {
    name: 'FTPS',
    parts: [['ftps://', 'Protocol'], ['sam', 'User'], ['@'], ['studio', 'Server'], ['/art', 'Folder']],
    hint: 'Explicit FTPS encrypts both commands and files with TLS',
  },
  {
    name: 'FTP',
    parts: [['ftp://', 'Protocol'], ['sam', 'User'], ['@'], ['studio', 'Server'], ['/art', 'Folder']],
    hint: 'Elsewhere asks before connecting because FTP sends passwords and files unencrypted',
  },
];
